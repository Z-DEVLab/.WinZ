//! Slow work happens on other threads; results come back as events.
#[path = "archive.service.rs"]
pub mod archive;
#[path = "events.service.rs"]
pub mod events;
#[path = "jobs.service.rs"]
pub mod jobs;
#[path = "pictures.service.rs"]
pub mod pictures;
#[path = "search.service.rs"]
pub mod search;
#[path = "watch.service.rs"]
pub mod watch;
