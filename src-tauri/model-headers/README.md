# Whisper GGML headers

These files contain only the model dimensions, mel filters, and vocabulary, up
to the first tensor record. The trained weights are downloaded from Hugging Face
and verified before conversion by Saptac.

- `large-v3-sr-cmb.ggml-header`: [Sagicc/whisper-large-v3-sr-cmb](https://huggingface.co/Sagicc/whisper-large-v3-sr-cmb/tree/ee8c1d7),
  Apache-2.0, with 128-bin OpenAI Whisper mel filters.
- `medium-sr-fleurs.ggml-header`: [Sagicc/whisper-medium-sr-fleurs](https://huggingface.co/Sagicc/whisper-medium-sr-fleurs/tree/eb8d505),
  Apache-2.0, with 80-bin OpenAI Whisper mel filters.

The headers were extracted from local conversions using the
[whisper.cpp converter](https://github.com/ggml-org/whisper.cpp/blob/master/models/convert-h5-to-ggml.py)
and [OpenAI Whisper mel filters](https://github.com/openai/whisper/blob/main/whisper/assets/mel_filters.npz),
both from MIT-licensed repositories. The converter in `src/safetensors.rs` writes
the tensor records after these fixed headers.
