//! Opt-in request timing, aggregated per phase. The ordinary engine path does
//! not read a clock or allocate a trace map.
use serde_json::{json, Value};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    fs::{self, File},
    io::{BufWriter, Write},
    path::PathBuf,
    time::Instant,
};

thread_local! {
    static ACTIVE: RefCell<Option<BTreeMap<&'static str, u64>>> = const { RefCell::new(None) };
}

pub fn begin() {
    ACTIVE.with(|active| *active.borrow_mut() = Some(BTreeMap::new()));
}

pub fn record(phase: &'static str, nanos: u64) {
    ACTIVE.with(|active| {
        if let Some(phases) = active.borrow_mut().as_mut() {
            *phases.entry(phase).or_default() += nanos;
        }
    });
}

pub struct Span {
    phase: &'static str,
    start: Option<Instant>,
}

pub fn span(phase: &'static str) -> Span {
    Span {
        phase,
        start: ACTIVE.with(|active| active.borrow().is_some().then(Instant::now)),
    }
}

impl Drop for Span {
    fn drop(&mut self) {
        if let Some(start) = self.start {
            record(self.phase, start.elapsed().as_nanos() as u64);
        }
    }
}

/// Each process writes its own file; session protocol output is unchanged.
pub struct Writer(BufWriter<File>);

impl Writer {
    pub fn open() -> Option<Self> {
        let dir = PathBuf::from(std::env::var_os("GRAPHTYPE_PROFILE_DIR")?);
        if dir.as_os_str().is_empty() {
            return None;
        }
        let result = fs::create_dir_all(&dir)
            .and_then(|()| File::create(dir.join(format!("rust-{}.jsonl", std::process::id()))));
        match result {
            Ok(file) => Some(Self(BufWriter::new(file))),
            Err(error) => {
                eprintln!("GraphType profile: {error}");
                None
            }
        }
    }

    pub fn finish(&mut self, key: Value, op: &str, preview: bool, frame: Value) {
        let phases = ACTIVE.with(|active| active.borrow_mut().take().unwrap_or_default());
        let entry = json!({"pid": std::process::id(), "key": key, "op": op,
                           "preview": preview, "frame": frame, "phases_ns": phases});
        // Timing failure must never invalidate an otherwise successful response.
        let _ = serde_json::to_writer(&mut self.0, &entry);
        let _ = self.0.write_all(b"\n");
    }
}
