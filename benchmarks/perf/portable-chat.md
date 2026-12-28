# Portable chat on an Apple M4

The 360M model handled some short factual questions better, but missed others. The 1.7B model took roughly nine times as long as 135M at the median and missed more expected terms. That result led us to keep 1.7B available by explicit ID and limit automatic selection to 135M and 360M.

| SmolLM2 INT8 | First request | Warm median | Completion tokens/s | Expected keyword present |
| --- | ---: | ---: | ---: | ---: |
| 135M | 821 ms | 271 ms | 51.74 | 9/12 |
| 360M | 870 ms | 465 ms | 20.20 | 9/12 |
| 1.7B | 5,505 ms | 2,469 ms | 2.40 | 7/12 |

[Raw responses and timings](portable-chat-m4.json) come from one run on a physical 16 GiB M4 Mac, macOS 26.6.1, debug Python extension, ONNX Runtime 1.20.1, two CPU threads and greedy generation capped at 24 tokens. Each model received one untimed-for-median warmup, then the same 12 prompts. Request time includes tokenization and prefill. Throughput divides all generated tokens by total warm request time. Output lengths differ and other processes were active. The first request includes loading the model after computing its file hash. These measurements do not predict phone performance.

A keyword match is a diagnostic only. Both larger models said that 3 is larger than 11 and received a match because they mentioned 11. The 135M model mentioned the right price and then contradicted itself. No overall quality advantage is established by these prompts.

## Reproduce

Use the current source checkout and Python 3.11 or later with the ONNX extra. Prepare the [three models](../../sdks/MODELS.md#choose-a-chat-model-for-the-device) first.

```sh
local-intelligence setup chat --root ./models
local-intelligence setup smollm2-360m-instruct-int8 --root ./models
local-intelligence setup smollm2-1.7b-instruct-int8 --root ./models
python3 benchmarks/perf/portable_chat.py ./models/smollm2-135m-instruct-int8 \
  ./models/smollm2-360m-instruct-int8 ./models/smollm2-1.7b-instruct-int8
```
