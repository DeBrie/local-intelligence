# LocalIntelligence for .NET 10

The release package includes native libraries for Linux x64 and macOS arm64. Local builds include just the build host by default. All calls are synchronous. For inference, set `ORT_DYLIB_PATH` to an ONNX Runtime library with API 20 and provide the model files separately.

```csharp
using LocalIntelligence;
using System.Text.Json;

var device = Client.Call<JsonElement>(new { op = "device" });
Console.WriteLine(device.GetProperty("cpuThreads"));
```

Use `Client.Execute(json)` to return the raw response. Invalid requests raise `InvalidOperationException`. See the repository's `sdks/README.md` for operations, model files and optional streaming.
