//! Test-only binary tensor transport from the PyTorch parity fixture.

use engine::{
    network::{ActionRow, Layout, Network, Optimizer, TrainingRow},
    Outcome,
};
use std::io::{self, Read, Write};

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

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut input = io::BufReader::new(io::stdin().lock());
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
    let prediction = model.forward(&board, &globals, &actions)?;
    let mut output = io::BufWriter::new(io::stdout().lock());
    for value in std::iter::once(prediction.value).chain(prediction.logits) {
        output.write_all(&value.to_le_bytes())?;
    }
    if std::env::args().nth(1).as_deref() == Some("train") {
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
            for value in gradient.into_iter().chain(model.weights().iter().copied()) {
                output.write_all(&value.to_le_bytes())?;
            }
        }
    }
    output.flush()?;
    Ok(())
}
