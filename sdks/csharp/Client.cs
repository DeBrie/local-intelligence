using System.Runtime.ExceptionServices;
using System.Runtime.InteropServices;
using System.Text.Json;

namespace LocalIntelligence;

public static class Client
{
    private const string Library = "local_intelligence_sdk";

    [UnmanagedFunctionPointer(CallingConvention.Cdecl)]
    private delegate int Listener(IntPtr bytes, nuint length, IntPtr context);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
    private static extern int li_execute([MarshalAs(UnmanagedType.LPUTF8Str)] string request,
        Listener? listener, IntPtr context, out IntPtr output);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl)]
    private static extern void li_free(IntPtr output);

    /// <summary>Execute synchronously. Return false from onDelta to cancel generation.</summary>
    public static string Execute(string request, Func<string, bool>? onDelta = null)
    {
        ArgumentNullException.ThrowIfNull(request);
        if (request.Contains('\0')) throw new ArgumentException("Unexpected NUL in JSON", nameof(request));

        ExceptionDispatchInfo? failure = null;
        Listener? listener = onDelta is null ? null : (bytes, length, _) =>
        {
            try
            {
                return onDelta(Marshal.PtrToStringUTF8(bytes, checked((int)length))!) ? 1 : 0;
            }
            catch (Exception error)
            {
                // Never unwind through Rust. Rethrow after the native call returns.
                failure = ExceptionDispatchInfo.Capture(error);
                return 0;
            }
        };
        int status = li_execute(request, listener, IntPtr.Zero, out var output);
        try
        {
            failure?.Throw();
            string result = Marshal.PtrToStringUTF8(output)!;
            if (status != 0) throw new InvalidOperationException(result);
            return result;
        }
        finally
        {
            li_free(output);
        }
    }

    public static JsonElement Models(string action = "list", string modelId = "", string modelRoot = "") =>
        Call<JsonElement>(new { op = "model." + action, modelId, modelRoot });

    private static readonly JsonSerializerOptions Options = new(JsonSerializerDefaults.Web);

    public static T? Call<T>(object request, Func<string, bool>? onDelta = null) =>
        JsonSerializer.Deserialize<T>(Execute(JsonSerializer.Serialize(request, Options), onDelta), Options);
}
