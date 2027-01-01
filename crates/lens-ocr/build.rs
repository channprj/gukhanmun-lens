use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use lens_assets::asset;

/// The value that leaves the recognizer's body: 120 numbers per text position.
const FEATURES: &str = "p2o.pd_op.transpose.8.0";
/// The score of each of 30,246 characters per text position, before the softmax that reading does not need.
const SCORES: &str = "p2o.pd_op.add.79.0";

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let (body, head) = split(&fs::read(asset("int8.onnx")).unwrap());
    fs::write(out.join("body.onnx"), body).unwrap();
    fs::write(out.join("head.onnx"), head).unwrap();
    embed("DET", &asset("det.onnx"));
    embed("BODY", &out.join("body.onnx"));
    embed("HEAD", &out.join("head.onnx"));
    embed("CHARSET", &asset("charset.json"));

    // ONNX Runtime's static library calls `__isPlatformVersionAtLeast`, which only clang links by itself.
    if env::var("CARGO_CFG_TARGET_OS").unwrap() == "macos" {
        let clang = Command::new("clang")
            .arg("--print-resource-dir")
            .output()
            .expect("run clang");
        let dir = String::from_utf8(clang.stdout).unwrap();
        println!("cargo:rustc-link-search=native={}/lib/darwin", dir.trim());
        println!("cargo:rustc-link-lib=static=clang_rt.osx");
    }
}

fn embed(var: &str, path: &Path) {
    println!("cargo:rustc-env={var}={}", path.display());
}

/// Cuts the recognizer in two so that the head, whose buffers hold 30,246 numbers per text position, can run on
/// a few positions at a time.
fn split(model: &[u8]) -> (Vec<u8>, Vec<u8>) {
    const GRAPH: u64 = 7;
    const NODE: u64 = 1;
    const INPUT: u64 = 11;
    const OUTPUT: u64 = 12;
    const VALUE_INFO: u64 = 13;

    let graph = fields(model).find(|f| f.0 == GRAPH).expect("graph").1;
    let all = |number| fields(graph).filter(move |f| f.0 == number).map(|f| f.1);
    let nodes: Vec<&[u8]> = all(NODE).collect();
    let after = |value| {
        1 + nodes
            .iter()
            .position(|n| names(n, 2).any(|o| o == value))
            .expect(value)
    };
    let value = |name| {
        all(VALUE_INFO)
            .find(|v| names(v, 1).any(|n| n == name))
            .expect(name)
    };

    let build = |nodes: &[&[u8]], input: &[u8], output: &[u8]| {
        let mut part = Vec::new();
        for node in nodes {
            put(&mut part, NODE, node);
        }
        for (number, data) in fields(graph) {
            let keep = match number {
                2 => true, // name
                5 => nodes
                    .iter()
                    .any(|n| names(n, 1).any(|i| names(data, 8).any(|t| t == i))), // initializer
                _ => false,
            };
            if keep {
                put(&mut part, number, data);
            }
        }
        put(&mut part, INPUT, input);
        put(&mut part, OUTPUT, output);

        let mut model_part = vec![0x08, 0x07]; // ir_version = 7
        fields(model)
            .filter(|f| f.0 == 8)
            .for_each(|f| put(&mut model_part, 8, f.1)); // opset_import
        put(&mut model_part, GRAPH, &part);
        model_part
    };
    let image = all(INPUT).next().expect("input");
    let (cut, end) = (after(FEATURES), after(SCORES));
    (
        build(&nodes[..cut], image, value(FEATURES)),
        build(&nodes[cut..end], value(FEATURES), value(SCORES)),
    )
}

/// Length-delimited fields of a protobuf message, as (number, content). Other field types are skipped.
fn fields(mut data: &[u8]) -> impl Iterator<Item = (u64, &[u8])> {
    std::iter::from_fn(move || {
        while !data.is_empty() {
            let key = varint(&mut data);
            let size = match key & 7 {
                0 => {
                    varint(&mut data);
                    continue;
                }
                1 => 8,
                2 => varint(&mut data) as usize,
                5 => 4,
                other => panic!("protobuf wire type {other}"),
            };
            let (content, rest) = data.split_at(size);
            data = rest;
            if key & 7 == 2 {
                return Some((key >> 3, content));
            }
        }
        None
    })
}

fn names(message: &[u8], number: u64) -> impl Iterator<Item = &str> {
    fields(message)
        .filter(move |f| f.0 == number)
        .filter_map(|f| std::str::from_utf8(f.1).ok())
}

fn varint(data: &mut &[u8]) -> u64 {
    let mut value = 0;
    for shift in (0..64).step_by(7) {
        let (&byte, rest) = data.split_first().expect("truncated varint");
        *data = rest;
        value |= u64::from(byte & 0x7f) << shift;
        if byte < 0x80 {
            break;
        }
    }
    value
}

fn put(out: &mut Vec<u8>, number: u64, content: &[u8]) {
    for mut value in [number << 3 | 2, content.len() as u64] {
        while value >= 0x80 {
            out.push(value as u8 | 0x80);
            value >>= 7;
        }
        out.push(value as u8);
    }
    out.extend_from_slice(content);
}
