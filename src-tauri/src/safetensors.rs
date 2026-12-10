//! Converts the verified F32 Whisper checkpoints selected by `models` to GGML.
use half::f16;
use serde::Deserialize;
use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::Path;

#[derive(Deserialize)]
struct Tensor {
    dtype: String,
    shape: Vec<u32>,
    data_offsets: [u64; 2],
}

pub fn append_shard(
    path: &Path,
    output: &mut impl Write,
    mut check: impl FnMut() -> io::Result<()>,
) -> io::Result<usize> {
    let mut input = File::open(path)?;
    let file_size = input.metadata()?.len();
    let mut length = [0; 8];
    input.read_exact(&mut length)?;
    let length = u64::from_le_bytes(length);
    if length > 1_048_576 || length + 8 > file_size {
        return Err(invalid("Unexpected Safetensors header size"));
    }
    let mut header = vec![0; length as usize];
    input.read_exact(&mut header)?;
    let mut entries: HashMap<String, serde_json::Value> = serde_json::from_slice(&header)?;
    entries.remove("__metadata__");
    let mut tensors = Vec::with_capacity(entries.len());
    for (name, value) in entries {
        if name != "proj_out.weight" {
            tensors.push((ggml_name(&name)?, serde_json::from_value::<Tensor>(value)?));
        }
    }
    tensors.sort_unstable_by_key(|(_, tensor)| tensor.data_offsets[0]);

    let mut source = vec![0; 256 * 1024];
    let mut converted = Vec::with_capacity(source.len());
    for (name, tensor) in &tensors {
        check()?;
        let [start, end] = tensor.data_offsets;
        let mut shape: Vec<u32> = tensor
            .shape
            .iter()
            .copied()
            .filter(|&dim| dim != 1)
            .collect();
        let conv_bias = matches!(name.as_str(), "encoder.conv1.bias" | "encoder.conv2.bias");
        if conv_bias {
            shape.push(1);
        }
        let elements = shape
            .iter()
            .try_fold(1_u64, |size, &dim| size.checked_mul(u64::from(dim)));
        let bytes = elements.and_then(|size| size.checked_mul(4));
        if tensor.dtype != "F32"
            || shape.is_empty()
            || end <= start
            || bytes != Some(end - start)
            || end > file_size - (length + 8)
        {
            return Err(invalid(format!("Unexpected shape or data type for {name}")));
        }
        let keep_f32 = shape.len() == 1 || conv_bias || name.ends_with(".positional_embedding");
        let ggml_type = u32::from(!keep_f32);
        write_tensor_header(output, name, &shape, ggml_type)?;
        input.seek(SeekFrom::Start(8 + length + start))?;
        let mut remaining = end - start;
        while remaining != 0 {
            check()?;
            let count = remaining.min(source.len() as u64) as usize;
            input.read_exact(&mut source[..count])?;
            converted.clear();
            for word in source[..count].chunks_exact(4) {
                let half = f16::from_f32(f32::from_le_bytes([word[0], word[1], word[2], word[3]]));
                if keep_f32 {
                    // Match the reference converter's F16 rounding for these F32 tensors.
                    converted.extend_from_slice(&half.to_f32().to_le_bytes());
                } else {
                    converted.extend_from_slice(&half.to_le_bytes());
                }
            }
            output.write_all(&converted)?;
            remaining -= count as u64;
        }
    }
    Ok(tensors.len())
}

fn write_tensor_header(
    output: &mut impl Write,
    name: &str,
    shape: &[u32],
    ggml_type: u32,
) -> io::Result<()> {
    for value in [shape.len() as u32, name.len() as u32, ggml_type] {
        output.write_all(&value.to_le_bytes())?;
    }
    for dim in shape.iter().rev() {
        output.write_all(&dim.to_le_bytes())?;
    }
    output.write_all(name.as_bytes())
}

fn ggml_name(name: &str) -> io::Result<String> {
    let name = name.strip_prefix("model.").ok_or_else(|| invalid(name))?;
    let parts: Vec<_> = name.split('.').collect();
    let mapped = match parts.as_slice() {
        [side, "layers", layer, tail @ .., weight] => {
            let part = match tail.join(".").as_str() {
                "self_attn.k_proj" => "attn.key",
                "self_attn.q_proj" => "attn.query",
                "self_attn.v_proj" => "attn.value",
                "self_attn.out_proj" => "attn.out",
                "self_attn_layer_norm" => "attn_ln",
                "encoder_attn.k_proj" => "cross_attn.key",
                "encoder_attn.q_proj" => "cross_attn.query",
                "encoder_attn.v_proj" => "cross_attn.value",
                "encoder_attn.out_proj" => "cross_attn.out",
                "encoder_attn_layer_norm" => "cross_attn_ln",
                "fc1" => "mlp.0",
                "fc2" => "mlp.2",
                "final_layer_norm" => "mlp_ln",
                _ => return Err(invalid(name)),
            };
            format!("{side}.blocks.{layer}.{part}.{weight}")
        }
        ["encoder", "layer_norm", weight] => format!("encoder.ln_post.{weight}"),
        ["decoder", "layer_norm", weight] => format!("decoder.ln.{weight}"),
        [side, "embed_positions", "weight"] => format!("{side}.positional_embedding"),
        ["decoder", "embed_tokens", "weight"] => "decoder.token_embedding.weight".into(),
        ["encoder", "conv1" | "conv2", "weight" | "bias"] => name.into(),
        _ => return Err(invalid(name)),
    };
    Ok(mapped)
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}
