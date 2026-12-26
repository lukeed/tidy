//! One pass with a reused formatter, or a new one per file with `--fresh`.
//! Keep allocation counting out of the timing benchmark.
//!
//!   cargo run --release --example allocations -- [--fresh] <paths...>

use std::alloc::{GlobalAlloc, Layout, System};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use tidy::csharp::{Formatter, Options};

#[global_allocator]
static ALLOCATOR: Counting = Counting;

struct Counting;

static CALLS: AtomicUsize = AtomicUsize::new(0);
static BYTES: AtomicUsize = AtomicUsize::new(0);
static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

fn record(bytes: usize) {
  CALLS.fetch_add(1, Relaxed);
  BYTES.fetch_add(bytes, Relaxed);
  PEAK.fetch_max(LIVE.fetch_add(bytes, Relaxed) + bytes, Relaxed);
}

// SAFETY: Forward each allocation, reallocation and free to System with unchanged
// pointers, layouts and sizes. Updating the counters does not allocate or unwind.
unsafe impl GlobalAlloc for Counting {
  unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
    let ptr = unsafe { System.alloc(layout) };
    if !ptr.is_null() {
      record(layout.size());
    }
    ptr
  }

  unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
    LIVE.fetch_sub(layout.size(), Relaxed);
    unsafe { System.dealloc(ptr, layout) }
  }

  unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
    let ptr = unsafe { System.realloc(ptr, layout, size) };
    if !ptr.is_null() {
      LIVE.fetch_sub(layout.size(), Relaxed);
      record(size);
    }
    ptr
  }
}

fn main() {
  let mut texts = Vec::new();
  let mut fresh = false;
  for path in std::env::args_os().skip(1) {
    if path == "--fresh" {
      fresh = true;
    } else {
      csharp_bench::read(Path::new(&path), &mut texts);
    }
  }
  assert!(!texts.is_empty(), "no UTF-8 .cs files in the corpus");
  let options = Options::default();
  let mut formatter = Formatter::default();
  let mut rejects = 0;
  let mut changed = 0;
  let start = LIVE.load(Relaxed);
  PEAK.store(start, Relaxed);
  CALLS.store(0, Relaxed);
  BYTES.store(0, Relaxed);
  for text in &texts {
    if fresh {
      formatter = Formatter::default();
    }
    match formatter.format(text, &options) {
      Ok(output) => changed += usize::from(output != text),
      Err(_) => rejects += 1,
    }
  }
  // Snapshot before constructing the report or dropping the formatter's buffers.
  let calls = CALLS.load(Relaxed);
  let bytes = BYTES.load(Relaxed);
  let peak = PEAK.load(Relaxed) - start;
  let retained = LIVE.load(Relaxed) - start;
  println!(
    "{}",
    serde_json::json!({
      "files": texts.len(), "rejects": rejects, "changed": changed,
      "allocations": calls, "bytes": bytes, "peak": peak, "retained": retained,
    })
  );
}
