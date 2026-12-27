using LocalIntelligence;
using System.Text.Json;

try
{
    Client.Execute("invalid");
    throw new Exception("Invalid request succeeded");
}
catch (InvalidOperationException) { }
if (Client.Call<JsonElement>(new { op = "device" }).GetProperty("cpuThreads").GetInt32() < 1)
    throw new Exception("Invalid device response");

if (!Client.Models().EnumerateArray().Any(model => model.GetProperty("operation").GetString() == "ocr"))
    throw new Exception("Missing OCR package");

while (Console.ReadLine() is { } request)
{
    using var fields = JsonDocument.Parse(request);
    var op = fields.RootElement.GetProperty("op").GetString();
    var generate = op == "rag.answer" && (fields.RootElement.TryGetProperty("modelPath", out _)
        || fields.RootElement.TryGetProperty("modelRoot", out _));
    if (op != "chat" && !generate)
    {
        Console.WriteLine(Client.Execute(request));
        continue;
    }
    string text = "";
    var result = Client.Execute(request, part => { text += part; return true; });
    using var json = JsonDocument.Parse(result);
    var answer = op == "chat" ? json.RootElement : json.RootElement.GetProperty("answer");
    if (text.Length == 0 || text != answer.GetString())
        throw new Exception("Missing streaming output");
    try
    {
        Client.Execute(request, _ => false);
        throw new Exception("Cancellation failed");
    }
    catch (InvalidOperationException e) when (e.Message.Contains("cancelled")) { }
    try
    {
        Client.Execute(request, _ => throw new ApplicationException());
        throw new Exception("Lost callback exception");
    }
    catch (ApplicationException) { }
    Console.WriteLine(result);
}
