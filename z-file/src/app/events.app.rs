//! Answers from other threads.
use super::{win, App, ANIMATE, DONE_STAYS, JOBS, MINUTE, REFRESH, SAVE, SEARCH};
use crate::core::place::{same, Place};
use crate::core::undo::Undo;
use crate::platform::folders::now;
use crate::services::events::Event;
use crate::services::jobs::{self, Outcome, Work};
use crate::ui::model::{Card, Job, JobState};
use smooth_compose::Bitmap;
use std::path::PathBuf;
use std::time::Instant;

impl App {
    pub(super) fn take_events(&mut self) {
        let events: Vec<Event> = self.events.try_iter().collect();
        for event in events {
            match event {
                Event::Listed(round, list) => self.listed(round, list),
                Event::Found(round, items) => {
                    if self.search.as_ref().is_some_and(|(id, _)| *id == round) {
                        self.m.here_mut().found(items);
                        self.measure_rows();
                        self.list_stale();
                    }
                }
                Event::Searched(round) => {
                    if self.search.as_ref().is_some_and(|(id, _)| *id == round) {
                        let tab = self.m.here_mut();
                        tab.searching = false;
                        // Found in the order of the folders; now all are there and can be put in order.
                        tab.sort_by(tab.sort);
                        self.list_stale();
                    }
                }
                Event::Drives(drives) => {
                    if drives != self.m.drives {
                        self.m.drives = drives;
                        self.stale.nav = true;
                        self.stale.status = true;
                        self.stale.main |= self.m.here().place == Place::Home;
                    }
                }
                Event::Picture(key, image) => {
                    let image = image.map(|i| Bitmap::new(i.w, i.h, i.bgra));
                    self.m.pictures.put(key, image);
                    self.stale.main = true;
                    self.stale.side = true;
                }
                Event::Count(path, count) => {
                    self.m.counts.put(path, count);
                    self.stale.main = true;
                    self.stale.side = true;
                }
                Event::Changed(folder) => {
                    let here = self.m.here().place.folder();
                    if here.is_some_and(|here| same(here, &folder)) {
                        win::timer(self.win, REFRESH, Some(150));
                    }
                }
                Event::Config => self.reload_settings(),
                Event::Ask(job, question) => {
                    self.questions.push_back((job, question));
                    self.ask_next();
                }
                Event::Finished(id, result) => self.finished(id, *result),
                Event::Renamed(old, Ok(new)) => {
                    self.rounds += 1;
                    let undo = Undo::Moved(vec![(old, new.clone())]);
                    self.changes.push(self.rounds, undo);
                    self.expect(&[new]);
                    self.refresh();
                }
                Event::Made(Ok(new)) => {
                    self.rounds += 1;
                    self.changes
                        .push(self.rounds, Undo::Made(vec![new.clone()]));
                    self.name_next = new.file_name().map(|n| n.to_string_lossy().into_owned());
                    self.expect(&[new]);
                    self.refresh();
                }
                Event::Renamed(_, Err(why)) | Event::Made(Err(why)) | Event::Trouble(why) => {
                    self.complain(why);
                }
            }
        }
    }

    /// Select these when the list comes back.
    fn expect(&mut self, made: &[PathBuf]) {
        let Some(here) = self.m.here().place.folder() else {
            return;
        };
        let names: Vec<String> = made
            .iter()
            .filter(|path| path.parent().is_some_and(|folder| same(folder, here)))
            .filter_map(|path| Some(path.file_name()?.to_string_lossy().into_owned()))
            .collect();
        if !names.is_empty() {
            self.m.here_mut().expect(names);
        }
    }

    pub(super) fn complain(&mut self, why: String) {
        self.rounds += 1;
        let id = self.rounds;
        self.m.jobs.push(Job {
            id,
            title: why,
            state: JobState::Failed,
        });
        self.closing.push((id, Instant::now() + DONE_STAYS * 2));
        self.jobs_changed();
    }

    pub(super) fn start(&mut self, work: Work) {
        self.rounds += 1;
        let id = self.rounds;
        let title = work.title();
        self.done_titles.push((id, work.done()));
        let progress = jobs::start(&self.out, id, work);
        self.m.jobs.push(Job {
            id,
            title,
            state: JobState::Running(progress),
        });
        // Small work is done before a card could be read; it only shows up if it takes longer.
        win::timer(self.win, JOBS, Some(120));
    }

    fn finished(&mut self, id: u64, result: Result<Outcome, String>) {
        let at = self.done_titles.iter().position(|(job, _)| *job == id);
        let title = at.map(|i| self.done_titles.remove(i).1).unwrap_or_default();
        self.m.jobs.retain(|job| job.id != id);
        self.see_drives();
        match result {
            Ok(done) => {
                if let Some(undo) = done.undo {
                    self.changes.push(id, undo);
                }
                if done.complete {
                    let undo = self.changes.has(id);
                    self.m.jobs.push(Job {
                        id,
                        title,
                        state: JobState::Done { undo },
                    });
                    let stays = if undo { DONE_STAYS } else { DONE_STAYS / 2 };
                    self.closing.push((id, Instant::now() + stays));
                }
                self.expect(&done.made);
            }
            Err(why) => self.complain(why),
        }
        self.m.counts.clear();
        self.refresh();
        self.jobs_changed();
    }

    pub(super) fn jobs_changed(&mut self) {
        self.stale.jobs = true;
        let any = !self.m.jobs.is_empty();
        win::timer(self.win, JOBS, any.then_some(120));
    }

    pub(super) fn drop_job(&mut self, id: u64) {
        self.m.jobs.retain(|job| job.id != id);
        self.jobs_changed();
    }

    pub(super) fn timer(&mut self, id: usize) {
        match id {
            ANIMATE => self.animate(),
            JOBS => {
                let now = Instant::now();
                let old: Vec<u64> = self
                    .closing
                    .iter()
                    .filter(|(_, at)| *at <= now)
                    .map(|(id, _)| *id)
                    .collect();
                self.closing.retain(|(_, at)| *at > now);
                let before = self.m.jobs.len();
                self.m.jobs.retain(|job| !old.contains(&job.id));
                if self.busy() || before != self.m.jobs.len() {
                    self.jobs_changed();
                }
            }
            REFRESH => {
                win::timer(self.win, REFRESH, None);
                // The name that is being typed must not lose its place.
                if self.m.typing.is_none() || self.m.here().is_search() {
                    self.m.counts.clear();
                    self.refresh();
                } else {
                    win::timer(self.win, REFRESH, Some(600));
                }
            }
            SEARCH => self.look_below(),
            SAVE => self.save(),
            MINUTE => {
                self.m.now = now();
                self.see_drives();
            }
            _ => {}
        }
    }

    fn animate(&mut self) {
        let to = self.scroll_to;
        let reduced = self.scene.motion.reduced;
        let tab = self.m.here_mut();
        let left = to - tab.scroll;
        if reduced || left.abs() < 0.6 {
            tab.scroll = to;
            win::timer(self.win, ANIMATE, None);
        } else {
            tab.scroll += left * 0.3;
        }
        self.stale.main = true;
    }

    pub(super) fn scroll_by(&mut self, by: f32) {
        self.scroll_to = (self.scroll_to + by).clamp(0.0, self.room());
        if self.scroll_to != self.m.here().scroll {
            win::timer(self.win, ANIMATE, Some(12));
        }
    }

    pub(super) fn answered(&mut self, answer: jobs::Answer) {
        if let Some(question) = self.asking.take() {
            let _ = question.answer.send(answer);
        }
        if matches!(self.m.card, Some(Card::Taken { .. })) {
            self.m.card = None;
            self.stale.card = true;
        }
        self.ask_next();
    }
}
