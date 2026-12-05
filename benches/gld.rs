use glide_ui::gld::{Document, State, Value, Viewport};
use std::{hint::black_box, time::Instant};

const SOURCE: &str = r#"
    component RowLabel {
        prop title: ""
        Text { text: $title }
    }
    Column {
        for item in $items key $item.id {
            RowLabel { title: $item.title }
        }
    }
"#;

fn measure<T>(label: &str, iterations: u32, mut operation: impl FnMut() -> T) {
    for _ in 0..10 {
        black_box(operation());
    }
    let start = Instant::now();
    for _ in 0..iterations {
        black_box(operation());
    }
    let microseconds = start.elapsed().as_secs_f64() * 1_000_000. / f64::from(iterations);
    println!("{label}: {microseconds:.2} µs/iteration ({iterations} iterations)");
}

fn main() {
    measure("parse one document with one component", 10_000, || {
        Document::parse(black_box(SOURCE)).unwrap()
    });
    let document = Document::parse(SOURCE).unwrap();
    let items = (0..1_000)
        .map(|index| {
            Value::Record(State::from([
                ("id".into(), format!("row-{index}").into()),
                ("title".into(), format!("Project task {index}").into()),
            ]))
        })
        .collect();
    let state = State::from([("items".into(), Value::List(items))]);
    measure("resolve 1,000 keyed component rows", 500, || {
        document
            .resolve(black_box(&state), Viewport::new(960., 720.), None)
            .unwrap()
    });
}
