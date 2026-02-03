use brains_core::Cue;
use brains_core::retrieval::cue_candidates;
use criterion::{Criterion, criterion_group, criterion_main};
use std::hint::black_box;

fn build_cues(count: usize) -> Vec<Cue> {
    let mut cues = Vec::with_capacity(count);
    for i in 0..count {
        let mut cue = Cue::new(format!("error-{i}"));
        cue.add_alias(format!("err-{i}"));
        cue.add_alias(format!("failure-{i}"));
        cues.push(cue);
    }
    cues
}

fn bench_cue_candidates(c: &mut Criterion) {
    let cues = build_cues(1_000);
    c.bench_function("cue_candidates_exact", |b| {
        b.iter(|| cue_candidates(black_box("error-512"), black_box(&cues), 2));
    });
    c.bench_function("cue_candidates_fuzzy", |b| {
        b.iter(|| cue_candidates(black_box("eror-512"), black_box(&cues), 2));
    });
}

criterion_group!(retrieval_benches, bench_cue_candidates);
criterion_main!(retrieval_benches);
