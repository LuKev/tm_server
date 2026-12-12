//! Compare native inference and two optimizer steps against PyTorch reference tensors.

use engine::{
    network::{ActionRow, Layout, Network, Optimizer, TrainingRow},
    Outcome,
};
use flate2::read::GzDecoder;
use std::fs::File;
use std::io::{self, BufReader, Read};

fn word(input: &mut impl Read) -> io::Result<[u8; 4]> {
    let mut bytes = [0; 4];
    input.read_exact(&mut bytes)?;
    Ok(bytes)
}

fn count(input: &mut impl Read) -> io::Result<usize> {
    Ok(u32::from_le_bytes(word(input)?) as usize)
}

fn floats(input: &mut impl Read, len: usize) -> io::Result<Vec<f32>> {
    (0..len)
        .map(|_| Ok(f32::from_le_bytes(word(input)?)))
        .collect()
}

fn fixture(channels: usize, part: &str) -> impl Read {
    let file = File::open(format!(
        "rust_engine/parity/fixtures/network/{channels}-{part}.gz"
    ))
    .unwrap();
    BufReader::new(GzDecoder::new(file))
}

fn compare(
    expected: &mut impl Read,
    label: &str,
    values: impl Iterator<Item = f32>,
    atol: f32,
    rtol: f32,
) -> io::Result<()> {
    for (i, value) in values.enumerate() {
        let target = f32::from_le_bytes(word(expected)?);
        assert!(
            (value - target).abs() <= atol + rtol * target.abs(),
            "{label}[{i}] expected {target}, got {value}"
        );
    }
    Ok(())
}

fn check(size: usize, order: &str) -> Result<(), Box<dyn std::error::Error>> {
    let mut input = fixture(size, "input");
    let mut expected = fixture(size, order);
    let (height, width, spatial, global, action, channels, blocks) = (
        count(&mut input)?,
        count(&mut input)?,
        count(&mut input)?,
        count(&mut input)?,
        count(&mut input)?,
        count(&mut input)?,
        count(&mut input)?,
    );
    let action_count = count(&mut input)?;
    let weight_count = count(&mut input)?;
    let layout = Layout {
        height,
        width,
        spatial,
        global,
        action,
        channels,
        blocks,
    };
    let mut model = Network::from_flat(layout, floats(&mut input, weight_count)?)?;
    let board = floats(&mut input, spatial * height * width)?;
    let globals = floats(&mut input, global)?;
    let rows = floats(&mut input, action * action_count)?;
    let mut actions = Vec::new();
    for features in rows.chunks_exact(action) {
        let first = i32::from_le_bytes(word(&mut input)?);
        let second = i32::from_le_bytes(word(&mut input)?);
        actions.push(ActionRow {
            features,
            cells: [first, second].map(|x| usize::try_from(x).ok()),
        });
    }
    assert_eq!(channels, size);
    if order == "reversed" {
        actions.reverse();
    }
    let prediction = model.forward(&board, &globals, &actions)?;
    compare(
        &mut expected,
        "prediction",
        std::iter::once(prediction.value).chain(prediction.logits),
        2e-5,
        2e-5,
    )?;
    let visits = (0..action_count)
        .map(|_| word(&mut input).map(u32::from_le_bytes))
        .collect::<io::Result<Vec<_>>>()?;
    let row = TrainingRow {
        spatial: &board,
        global: &globals,
        actions: &actions,
        visits: &visits,
        outcome: Outcome::Win,
    };
    let mut opt = Optimizer::new(0.01, 0.9, 0.0005)?;
    for _ in 0..2 {
        let (_, _, gradient) = model.gradient(&row)?;
        opt.step(&mut model, std::slice::from_ref(&row))?;
        compare(&mut expected, "gradient", gradient.into_iter(), 3e-5, 7e-4)?;
        compare(
            &mut expected,
            "weights",
            model.weights().iter().copied(),
            3e-6,
            2e-5,
        )?;
    }
    assert_eq!(input.read(&mut [0])?, 0);
    assert_eq!(expected.read(&mut [0])?, 0);
    Ok(())
}

#[test]
fn small_network() {
    for order in ["forward", "reversed"] {
        check(8, order).unwrap();
    }
}

#[test]
fn main_network() {
    for order in ["forward", "reversed"] {
        check(128, order).unwrap();
    }
}
