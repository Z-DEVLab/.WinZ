//! What is done with files.
use super::{clipboard, App, Later};
use crate::core::field::{name_trouble, Field};
use crate::core::item::{extension, Item};
use crate::core::place::{drive_letter, name_of, same, Place};
use crate::platform::{shell, window as win};
use crate::services::events::Event;
use crate::services::jobs::{self, explain, Work};
use crate::ui::model::{Act, Card, Deed, Typing, What};
use rf_win::{fileops, organize};
use std::path::{Path, PathBuf};
use winz_shared::{t, tf};

fn split(name: &str) -> (&str, String) {
    match extension(name) {
        "" => (name, String::new()),
        end => (&name[..name.len() - end.len() - 1], format!(".{end}")),
    }
}

impl App {
    pub(super) fn deed(&mut self, deed: Deed) {
        let paths = self.m.here().picked_paths();
        let folder = self.m.here().place.folder().map(Path::to_path_buf);
        let bin = self.m.here().place == Place::Bin;
        match deed {
            Deed::Open => self.open_picked(),
            Deed::OpenTab => {
                let folders = self.m.here().picked().into_iter().filter(|i| i.is_folder);
                let folders: Vec<PathBuf> = folders.map(Item::path).collect();
                for path in folders {
                    self.open_tab(Place::Folder(path));
                }
            }
            Deed::OpenWith => self
                .later
                .extend(paths.into_iter().take(1).map(Later::OpenWith)),
            Deed::Properties => {
                let one = paths.into_iter().next().or(folder);
                self.later.extend(one.map(Later::Properties));
            }
            Deed::Copy | Deed::Cut if !paths.is_empty() && !bin => {
                let put = clipboard::put_files(self.win.0 as isize, &paths, deed == Deed::Cut);
                if put.is_err() {
                    self.complain(t("App khác đang giữ clipboard. Thử lại sau vài giây.").into());
                }
                self.see_clipboard();
            }
            Deed::Paste => {
                self.see_clipboard();
                if let (Some((files, moving)), Some(to)) = (self.m.clip.clone(), folder) {
                    if moving {
                        clipboard::clear(self.win.0 as isize);
                        self.see_clipboard();
                    }
                    self.bring(files, to, moving);
                }
            }
            Deed::Rename => self.start_rename(),
            Deed::Pack if !paths.is_empty() && !bin => self.pack(paths),
            Deed::Unpack => self.unpack(),
            Deed::Delete if bin => self.ask_delete(paths, true),
            Deed::Delete => self.ask_delete(paths, false),
            Deed::Destroy => self.ask_delete(paths, true),
            Deed::Restore if !paths.is_empty() => self.start(Work::Restore(paths)),
            Deed::EmptyBin => self.open_card(
                Card::Sure {
                    title: t("Dọn sạch Thùng rác?").into(),
                    words: t("Mọi thứ trong Thùng rác sẽ mất hẳn, không lấy lại được.").into(),
                    button: t("Xoá hết").into(),
                    act: Act::SureEmpty,
                },
                None,
            ),
            Deed::Undo => {
                if let Some(undo) = self.changes.take_last() {
                    self.start(Work::TakeBack(undo));
                }
            }
            Deed::NewFolder => self.make(folder, true),
            Deed::NewFile => self.make(folder, false),
            Deed::CopyPath => {
                let list = if paths.is_empty() {
                    folder.into_iter().collect()
                } else {
                    paths
                };
                let text: Vec<_> = list.iter().map(|p| p.to_string_lossy()).collect();
                let _ = clipboard::put_text(self.win.0 as isize, &text.join("\r\n"));
            }
            Deed::Pin => {
                let one = self.m.here().main().filter(|item| item.is_folder);
                if let Some(path) = one.map(Item::path).or(folder) {
                    self.pin(&path);
                }
            }
            Deed::Terminal => {
                if let Some(folder) = folder {
                    self.shell_out(move || shell::terminal(&folder));
                }
            }
            Deed::Refresh => {
                self.m.counts.clear();
                self.refresh();
            }
            Deed::SelectAll => {
                let count = self.m.here().len();
                self.m.here_mut().picks.all(count);
                self.list_stale();
            }
            Deed::WindowsMenu => {
                let list = if paths.is_empty() {
                    folder.into_iter().collect()
                } else {
                    paths
                };
                let (x, y) = self.menu_at;
                let (r, scale) = (win::rect_of(self.win), self.scene.scale);
                let x = r.left + (x * scale) as i32;
                let y = r.top + (y * scale) as i32;
                self.later.push(Later::WindowsMenu(list, x, y));
            }
            _ => {}
        }
    }

    /// Starting a program can take a while.
    pub(super) fn shell_out(
        &self,
        what: impl FnOnce() -> windows::core::Result<()> + Send + 'static,
    ) {
        self.out.run("open", move |out| {
            if let Err(err) = what() {
                let cancelled = err.code().0 as u32 == 0x8007_04c7;
                let why = match err.code().0 as u32 {
                    0x8007_0483 => t("Chưa có app nào mở loại file này.").to_string(),
                    _ => explain(&err.into()),
                };
                if !cancelled {
                    out.send(Event::Trouble(why));
                }
            }
        });
    }

    pub(super) fn open_picked(&mut self) {
        if self.m.here().place == Place::Bin {
            return;
        }
        let items: Vec<(PathBuf, bool)> = self
            .m
            .here()
            .picked()
            .into_iter()
            .map(|item| (item.path(), item.is_folder))
            .collect();
        if let [(path, true)] = items.as_slice() {
            return self.go(Place::Folder(path.clone()));
        }
        // Nobody wants fifty windows by accident.
        for (path, is_folder) in items.into_iter().take(15) {
            if is_folder {
                self.open_tab(Place::Folder(path));
            } else {
                self.shell_out(move || shell::open(0, &path));
            }
        }
    }

    pub(super) fn bring(&mut self, files: Vec<PathBuf>, to: PathBuf, moving: bool) {
        if files.is_empty() {
            return;
        }
        if moving {
            let away: Vec<PathBuf> = files
                .into_iter()
                .filter(|file| !file.parent().is_some_and(|folder| same(folder, &to)))
                .collect();
            if !away.is_empty() {
                self.start(Work::Move(away, to));
            }
        } else {
            self.start(Work::Copy(files, to));
        }
    }

    fn ask_delete(&mut self, paths: Vec<PathBuf>, forever: bool) {
        let Some(first) = paths.first() else { return };
        let lost = !organize::on_fixed_drive(first) || organize::bin_settings(first).disabled;
        let forever = forever || lost;
        if !forever && !self.m.settings.confirm {
            self.start(Work::Recycle(paths));
            return;
        }
        let what = if let [_] = paths.as_slice() {
            let item = self.m.here().main();
            format!("\"{}\"", item.map(|i| i.name.clone()).unwrap_or_default())
        } else {
            tf("{} mục", &[&paths.len()])
        };
        let (title, words, button) = match (forever, lost) {
            (false, _) => (
                tf("Xoá {}?", &[&what]),
                t("File sẽ vào Thùng rác và khôi phục được từ đó."),
                t("Xoá"),
            ),
            (true, true) => (
                tf("Xoá hẳn {}?", &[&what]),
                t("Ổ này không dùng Thùng rác nên file sẽ mất hẳn, không lấy lại được."),
                t("Xoá hẳn"),
            ),
            (true, false) => (
                tf("Xoá hẳn {}?", &[&what]),
                t("File sẽ mất hẳn, không lấy lại được từ Thùng rác."),
                t("Xoá hẳn"),
            ),
        };
        self.open_card(
            Card::Sure {
                title,
                words: words.into(),
                button: button.into(),
                act: Act::Sure(paths, forever),
            },
            None,
        );
    }

    fn pack(&mut self, paths: Vec<PathBuf>) {
        let Some(folder) = paths[0].parent().map(Path::to_path_buf) else {
            return;
        };
        let stem = match paths.as_slice() {
            [one] if one.is_dir() => name_of(one),
            [one] => split(&name_of(one)).0.to_string(),
            _ => name_of(&folder),
        };
        let to = fileops::unique_name(&folder, &stem.replace(['\\', ':'], " "), ".zip");
        self.start(Work::Pack(paths, to));
    }

    fn unpack(&mut self) {
        let Some(item) = self.m.here().main() else {
            return;
        };
        let to = fileops::unique_name(&item.folder, split(&item.name).0, "");
        let work = Work::Unpack(item.path(), to);
        self.start(work);
    }

    fn make(&mut self, folder: Option<PathBuf>, is_folder: bool) {
        let Some(dir) = folder else { return };
        if self.m.here().is_search() {
            self.end_search();
        }
        self.out.run("new", move |out| {
            let made = if is_folder {
                fileops::new_folder(&dir, t("Thư mục mới"))
            } else {
                fileops::new_text_file(&dir, t("Văn bản mới"))
            };
            out.send(Event::Made(made.map_err(|err| explain(&err))));
        });
    }

    pub(super) fn pin(&mut self, path: &Path) {
        self.m.saved.pin(path);
        self.stale.nav = true;
        self.stale.main |= self.m.here().place == Place::Home;
        self.save_soon();
    }

    pub(super) fn start_rename(&mut self) {
        if self.m.here().place == Place::Bin {
            return;
        }
        let Some(i) = self.m.here().picks.main() else {
            return;
        };
        let Some(item) = self.m.here().item(i) else {
            return;
        };
        let (path, field) = (item.path(), Field::for_name(&item.name, item.is_folder));
        self.m.typing = Some(Typing {
            what: What::Rename(path),
            field,
            trouble: None,
        });
        self.m.here_mut().picks.only(i);
        self.reveal(i);
        self.list_stale();
    }

    /// Returns false when the name cannot be used and the field stays open.
    pub(super) fn end_rename(&mut self, path: PathBuf, name: &str, leave: bool) -> bool {
        let name = name.trim();
        let same_name = name_of(&path) == name;
        if !same_name {
            if let Some(why) = name_trouble(name) {
                if !leave {
                    if let Some(typing) = &mut self.m.typing {
                        typing.trouble = Some(why.into());
                    }
                    self.list_stale();
                    return false;
                }
            } else {
                let name = name.to_string();
                self.out.run("rename", move |out| {
                    let done = jobs::rename(&path, &name);
                    out.send(Event::Renamed(path, done));
                });
            }
        }
        self.m.typing = None;
        self.list_stale();
        true
    }

    /// Whether files that are pulled here would be moved. `None`: they cannot be put here.
    pub(super) fn would_move(
        &self,
        files: &[PathBuf],
        to: &Path,
        wish: crate::platform::drag::Wish,
    ) -> Option<bool> {
        use crate::platform::drag::Wish;
        let first = files.first()?;
        let inside = |file: &PathBuf| rf_win::fileops::name_inside(to, file) || same(to, file);
        if files.iter().any(inside) {
            return None;
        }
        let moving = match wish {
            Wish::Copy => false,
            Wish::Move => true,
            Wish::Usual => drive_letter(first).is_some() && drive_letter(first) == drive_letter(to),
        };
        let at_home = files
            .iter()
            .all(|file| file.parent().is_some_and(|folder| same(folder, to)));
        (!(moving && at_home)).then_some(moving)
    }
}

#[cfg(test)]
mod tests {
    use super::split;

    #[test]
    fn names_are_split_at_their_ending() {
        assert_eq!(split("Báo cáo.v2.zip"), ("Báo cáo.v2", ".zip".into()));
        assert_eq!(split("README"), ("README", String::new()));
    }
}
