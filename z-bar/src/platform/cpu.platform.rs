//! How busy the processor is, as the Task Manager of Windows says it: work done compared to what
//! the processor does at its base speed, not just the time in which it was not idle.
use crate::core::usage::share;
use windows::core::w;
use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::Performance::{
    PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterValue,
    PdhOpenQueryW, PDH_FMT_COUNTERVALUE, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY,
};
use windows::Win32::System::Threading::GetSystemTimes;

#[derive(Default)]
pub struct Cpu {
    work: Option<Work>,
    asked: bool,
    times: Option<[u64; 3]>,
    last: f32,
}

impl Cpu {
    /// In percent, since the last call.
    pub fn load(&mut self) -> f32 {
        if !self.asked {
            self.asked = true;
            self.work = Work::new();
        }
        let by_time = self.by_time();
        self.last = self
            .work
            .as_ref()
            .and_then(Work::read)
            .map_or(by_time, |percent| percent.clamp(0.0, 100.0) as f32);
        self.last
    }

    pub fn last(&self) -> f32 {
        self.last
    }

    /// For computers without the counter.
    fn by_time(&mut self) -> f32 {
        let mut t = [FILETIME::default(); 3];
        let [idle, kernel, user] = &mut t;
        // SAFETY: three valid pointers to local values.
        if unsafe { GetSystemTimes(Some(idle), Some(kernel), Some(user)) }.is_err() {
            return 0.0;
        }
        let now = t.map(|t| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime));
        let Some(before) = self.times.replace(now) else {
            return 0.0;
        };
        let since = |i: usize| now[i].saturating_sub(before[i]) as f64;
        // Kernel time includes idle time.
        let all = since(1) + since(2);
        share(all - since(0), all)
    }
}

struct Work {
    query: PDH_HQUERY,
    counter: PDH_HCOUNTER,
}

impl Work {
    fn new() -> Option<Self> {
        let mut query = PDH_HQUERY::default();
        // SAFETY: the query is closed when this is dropped.
        if unsafe { PdhOpenQueryW(None, 0, &mut query) } != 0 {
            return None;
        }
        let mut work = Self {
            query,
            counter: PDH_HCOUNTER::default(),
        };
        let path = w!(r"\Processor Information(_Total)\% Processor Utility");
        // SAFETY: a constant path and a pointer to a local value.
        let status = unsafe { PdhAddEnglishCounterW(query, path, 0, &mut work.counter) };
        (status == 0).then_some(work)
    }

    /// Nothing in the first round, because this is a difference.
    fn read(&self) -> Option<f64> {
        let mut value = PDH_FMT_COUNTERVALUE::default();
        // SAFETY: the counter belongs to the open query.
        unsafe {
            if PdhCollectQueryData(self.query) != 0 {
                return None;
            }
            let status =
                PdhGetFormattedCounterValue(self.counter, PDH_FMT_DOUBLE, None, &mut value);
            (status == 0 && value.CStatus <= 1).then_some(value.Anonymous.doubleValue)
        }
    }
}

impl Drop for Work {
    fn drop(&mut self) {
        // SAFETY: the query was opened by `new` and is closed once.
        unsafe { PdhCloseQuery(self.query) };
    }
}
