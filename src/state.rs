//! Everything a run needs to go on later: particles, glue, and what the recorder knows. Written when a run pauses or ends.
use crate::{gpu::col, record::{Meta, Track}, sim::Sim};
use anyhow::{bail, Context, Result};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::{io::{Read, Write}, path::Path};

pub const FILE: &str = "state.bin";
const MAGIC: &[u8; 8] = b"BLSTATE1";

#[derive(Serialize, Deserialize)]
pub struct Notes { pub stage: usize, pub t: f64, pub dt: f64, pub steps: u64, pub cfl: Option<f64>, /// short steps per step of each velocity field; none in states of versions up to 1.2.1
    #[serde(default)] pub rate: Vec<i32>, /// the momentum matrix holds the pressure too
    #[serde(default)] pub whole: bool, pub fired: usize, pub esum: f64, pub close: f64, pub tracks: Vec<Track>, pub meta: Meta }
pub struct State { pub notes: Notes, pub cols: Vec<Vec<f32>>, pub glue: (Vec<i32>, Vec<f32>, Vec<i32>) }

/// like bytes of all numbers together: compresses better
fn pack(v: &[u8]) -> Vec<u8> { let n = v.len() / 4; let mut o = vec![0; 4 * n]; for (i, q) in v.chunks_exact(4).enumerate() { for b in 0..4 { o[b * n + i] = q[b] } } zstd::bulk::compress(&o, 1).unwrap() }
fn unpack<T: bytemuck::Pod + Send>(z: &[u8]) -> Result<Vec<T>> { let b = zstd::stream::decode_all(z)?; let n = b.len() / 4; Ok((0..n).map(|i| bytemuck::pod_read_unaligned(&[b[i], b[n + i], b[2 * n + i], b[3 * n + i]])).collect()) }

pub fn save(dir: &Path, notes: &Notes, sim: &Sim) -> Result<()> {
    let tmp = dir.join("state.tmp"); let write = || -> Result<()> {
        let mut f = std::io::BufWriter::new(std::fs::File::create(&tmp)?); let h = serde_json::to_vec(notes)?; f.write_all(MAGIC)?; let mut put = |b: &[u8]| -> Result<()> { f.write_all(&(b.len() as u64).to_le_bytes())?; f.write_all(b)?; Ok(()) }; put(&h)?;
        for k in Sim::columns().collect::<Vec<_>>().chunks(8) { let a = k.iter().map(|&k| sim.gpu.take(k, None, sim.n)).collect::<Result<Vec<_>>>()?; for z in a.par_iter().map(|v| pack(bytemuck::cast_slice(v))).collect::<Vec<_>>() { put(&z)? } }
        let g = sim.glue()?; put(&pack(bytemuck::cast_slice(&g.0)))?; put(&pack(bytemuck::cast_slice(&g.1)))?; put(&pack(bytemuck::cast_slice(&g.2)))?; f.flush()?; Ok(())
    };
    let r = write(); if r.is_ok() { std::fs::rename(&tmp, dir.join(FILE))? } else { let _ = std::fs::remove_file(&tmp); } r
}
pub fn load(dir: &Path) -> Result<State> {
    let mut f = std::io::BufReader::new(std::fs::File::open(dir.join(FILE)).context("This run has no saved state to go on from")?); let mut m = [0; 8]; f.read_exact(&mut m)?; if &m != MAGIC { bail!("The saved state was written by another version of the app") }
    let mut get = || -> Result<Vec<u8>> { let mut n = [0; 8]; f.read_exact(&mut n)?; let mut b = vec![]; let n = u64::from_le_bytes(n); if (&mut f).take(n).read_to_end(&mut b)? as u64 != n { bail!("The saved state is damaged") } Ok(b) };
    let notes: Notes = serde_json::from_slice(&get()?)?; let ks: Vec<usize> = Sim::columns().collect(); let z = ks.iter().map(|_| get()).collect::<Result<Vec<_>>>()?; let mut cols = vec![vec![]; col::N]; for (k, v) in ks.iter().zip(z.par_iter().map(|z| unpack::<f32>(z)).collect::<Vec<_>>()) { cols[*k] = v? }
    Ok(State { notes, cols, glue: (unpack(&get()?)?, unpack(&get()?)?, unpack(&get()?)?) })
}
