use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::{
    features,
    network::{Network, Optimizer},
    position::{NATIVE_ACTION_VERSION, NATIVE_STATE_VERSION},
};

pub(super) type Digest = [u8; 32];
pub(super) const ZERO: Digest = [0; 32];
pub(super) const SCHEMA: [u8; 6] = [
    NATIVE_STATE_VERSION,
    NATIVE_ACTION_VERSION,
    features::FEATURE_VERSION as u8,
    1,
    0,
    0,
];
const CAP: u64 = 768 * 1024 * 1024;

pub(super) fn sha256(data: &[u8]) -> Digest {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut apply = |block: &[u8]| {
        let mut w = [0u32; 64];
        for (i, b) in block.chunks_exact(4).enumerate() {
            w[i] = u32::from_be_bytes(b.try_into().unwrap());
        }
        for i in 16..64 {
            let a = w[i - 15];
            let b = w[i - 2];
            w[i] = w[i - 16]
                .wrapping_add(a.rotate_right(7) ^ a.rotate_right(18) ^ (a >> 3))
                .wrapping_add(w[i - 7])
                .wrapping_add(b.rotate_right(17) ^ b.rotate_right(19) ^ (b >> 10));
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut s] = h;
        for i in 0..64 {
            let t1 = s
                .wrapping_add(e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25))
                .wrapping_add((e & f) ^ (!e & g))
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let t2 = (a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22))
                .wrapping_add((a & b) ^ (a & c) ^ (b & c));
            (a, b, c, d, e, f, g, s) = (t1.wrapping_add(t2), a, b, c, d.wrapping_add(t1), e, f, g);
        }
        for (x, y) in h.iter_mut().zip([a, b, c, d, e, f, g, s]) {
            *x = x.wrapping_add(y);
        }
    };
    let chunks = data.chunks_exact(64);
    let tail = chunks.remainder();
    for block in chunks {
        apply(block);
    }
    let mut end = [0u8; 128];
    end[..tail.len()].copy_from_slice(tail);
    end[tail.len()] = 0x80;
    let length = if tail.len() < 56 { 64 } else { 128 };
    end[length - 8..length].copy_from_slice(&((data.len() as u64) * 8).to_be_bytes());
    for block in end[..length].chunks_exact(64) {
        apply(block);
    }
    let mut digest = [0; 32];
    for (chunk, value) in digest.chunks_exact_mut(4).zip(h) {
        chunk.copy_from_slice(&value.to_be_bytes());
    }
    digest
}

pub(super) fn framed(magic: &[u8; 8], payload: Vec<u8>) -> Vec<u8> {
    let mut out = Vec::with_capacity(14 + payload.len() + 32);
    out.extend(magic);
    out.extend(SCHEMA);
    out.extend(payload);
    out.extend(sha256(&out));
    out
}

pub(super) fn open_frame<'a>(
    magic: &[u8; 8],
    bytes: &'a [u8],
) -> Result<(Reader<'a>, Digest), String> {
    if bytes.len() < 14 + 32 {
        return Err("artifact is truncated".into());
    }
    let end = bytes.len() - 32;
    let id: Digest = bytes[end..].try_into().unwrap();
    if bytes.get(..8) != Some(magic)
        || bytes.get(8..14) != Some(&SCHEMA)
        || sha256(&bytes[..end]) != id
    {
        return Err("artifact digest, kind or schema mismatch".into());
    }
    Ok((Reader(&bytes[14..end]), id))
}

pub(super) fn read(path: &Path) -> Result<Vec<u8>, String> {
    let mut f = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let size = f.metadata().map_err(err)?.len();
    if size > CAP {
        return Err("native artifact exceeds its size bound".into());
    }
    let mut bytes = Vec::with_capacity(size as usize);
    (&mut f)
        .take(CAP + 1)
        .read_to_end(&mut bytes)
        .map_err(err)?;
    if bytes.len() as u64 != size {
        return Err("native artifact changed during read".into());
    }
    Ok(bytes)
}

pub(super) fn publish(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if bytes.len() as u64 > CAP {
        return Err("refusing to publish an artifact beyond the reader size bound".into());
    }
    static TEMP: AtomicU64 = AtomicU64::new(0);
    let parent = path.parent().ok_or("missing artifact parent")?;
    let parent = if parent.as_os_str().is_empty() {
        Path::new(".")
    } else {
        parent
    };
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("invalid artifact name")?;
    let (temp, mut f) = loop {
        let p = parent.join(format!(
            ".{name}.tmp.{}.{}",
            std::process::id(),
            TEMP.fetch_add(1, Ordering::Relaxed)
        ));
        match OpenOptions::new().write(true).create_new(true).open(&p) {
            Ok(f) => break (p, f),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(err(e)),
        }
    };
    let result = (|| {
        f.write_all(bytes)
            .and_then(|()| f.sync_all())
            .map_err(err)?;
        match fs::hard_link(&temp, path) {
            Ok(()) => (),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && read(path)? == bytes => (),
            Err(e) => return Err(format!("refusing to replace {}: {e}", path.display())),
        }
        File::open(parent).and_then(|d| d.sync_all()).map_err(err)
    })();
    drop(f);
    let cleanup = fs::remove_file(temp).map_err(err);
    result.and(cleanup)
}

pub(super) fn err(e: std::io::Error) -> String {
    e.to_string()
}

pub(super) struct Reader<'a>(pub &'a [u8]);
impl Reader<'_> {
    pub fn take<const N: usize>(&mut self) -> Result<[u8; N], String> {
        if self.0.len() < N {
            return Err("artifact is truncated".into());
        }
        let (head, tail) = self.0.split_at(N);
        self.0 = tail;
        Ok(head.try_into().unwrap())
    }
    pub fn byte(&mut self) -> Result<u8, String> {
        Ok(self.take::<1>()?[0])
    }
    pub fn word(&mut self) -> Result<u32, String> {
        Ok(u32::from_le_bytes(self.take()?))
    }
    pub fn long(&mut self) -> Result<u64, String> {
        Ok(u64::from_le_bytes(self.take()?))
    }
    pub fn float(&mut self) -> Result<f32, String> {
        Ok(f32::from_bits(self.word()?))
    }
    pub fn done(self) -> Result<(), String> {
        if self.0.is_empty() {
            Ok(())
        } else {
            Err("artifact has trailing bytes".into())
        }
    }
}

const CHECKPOINT: &[u8; 8] = b"TMNATIVE";

pub(super) struct Checkpoint {
    pub net: Network,
    pub optimizer: Optimizer,
    pub cycle: u32,
    pub run: Digest,
    pub parent: Digest,
    pub replay: Digest,
}

impl Checkpoint {
    pub fn bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend(self.cycle.to_le_bytes());
        out.extend(self.run);
        out.extend(self.parent);
        out.extend(self.replay);
        let l = self.net.layout();
        out.extend((l.channels as u32).to_le_bytes());
        out.extend((l.blocks as u32).to_le_bytes());
        for f in [
            self.optimizer.learning_rate,
            self.optimizer.momentum,
            self.optimizer.weight_decay,
        ] {
            out.extend(f.to_le_bytes());
        }
        out.extend(self.optimizer.updates().to_le_bytes());
        for f in self.net.weights().iter().chain(self.optimizer.velocity()) {
            out.extend(f.to_le_bytes());
        }
        framed(CHECKPOINT, out)
    }

    pub fn load(path: &Path) -> Result<(Self, Digest), String> {
        let bytes = read(path)?;
        let (mut input, id) = open_frame(CHECKPOINT, &bytes)?;
        let cycle = input.word()?;
        let (run, parent, replay) = (input.take()?, input.take()?, input.take()?);
        let layout = features::layout(input.word()? as usize, input.word()? as usize);
        let optimizer = Optimizer::new(input.float()?, input.float()?, input.float()?)?;
        let updates = input.long()?;
        let n = layout.parameters()?;
        let velocities = if updates > 0 { n } else { 0 };
        let expected = 4 * (n + velocities);
        if input.0.len() != expected {
            return Err("checkpoint weights or optimizer state are incomplete".into());
        }
        let weights = (0..n)
            .map(|_| input.float())
            .collect::<Result<Vec<_>, _>>()?;
        let velocity = (0..velocities)
            .map(|_| input.float())
            .collect::<Result<Vec<_>, _>>()?;
        let optimizer = optimizer.restore(updates, velocity, n)?;
        input.done()?;
        let net = Network::from_flat(layout, weights)?;
        Ok((
            Self {
                net,
                optimizer,
                cycle,
                run,
                parent,
                replay,
            },
            id,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sha_known_vectors() {
        for (input, expected) in [
            (
                "abc",
                "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            ),
            (
                "",
                "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
            ),
            (
                "abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq",
                "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1",
            ),
        ] {
            assert_eq!(
                sha256(input.as_bytes())
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect::<String>(),
                expected
            );
        }
    }
}
