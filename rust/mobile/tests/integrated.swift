// Optional simulator checks for the combined SDK. Use only synthetic test data.
import Foundation

enum IntegratedSmoke {
    typealias Object = [String: Any]

    private static func encode(_ request: Object) throws -> String {
        String(decoding: try JSONSerialization.data(withJSONObject: request), as: UTF8.self)
    }

    private static func decode<T>(_ response: String, as type: T.Type) throws -> T {
        let value = try JSONSerialization.jsonObject(with: Data(response.utf8), options: [.fragmentsAllowed])
        guard let typed = value as? T else { fatalError("Unexpected SDK response type") }
        return typed
    }

    private static func call<T>(_ request: Object, as type: T.Type) throws -> T {
        let reply = try executeLocal(request: encode(request), listener: nil)
        return try decode(reply, as: type)
    }

    static func run(chat: Object, fixtures: String, reranker: String) throws {
        try checkGeneration(chat)
        let model = fixtures + "/parity/language/minilm"
        try checkEmbedding(model)
        try checkRetrieval(model, root: fixtures + "/benchmarks", reranker: reranker)
        _ = try call(["op": "unload"], as: Bool.self)
        print("Document masking, hybrid search and mobile handle checks passed.")
    }

    private static func checkGeneration(_ chat: Object) throws {
        let city: Object = ["type": "string", "minLength": 5, "maxLength": 6, "enum": ["Paris", "London"]]
        let schema: Object = ["type": "object", "properties": ["city": city],
                              "required": ["city"], "additionalProperties": false]
        var request = chat
        request["op"] = "chat.structured"
        request["maxTokens"] = 64
        request["schema"] = schema
        let result = try call(request, as: [String: String].self)
        precondition(["London", "Paris"].contains(result["city"] ?? "") && result.count == 1)
        request.removeValue(forKey: "schema")
        request["op"] = "chat.tools"
        request["prompt"] = "Look up the weather in Paris."
        request["toolChoice"] = "required"
        request["tools"] = [["name": "lookup", "parameters": schema]]
        let tool = try call(request, as: Object.self)
        let args = tool["arguments"] as? [String: String]
        precondition(tool["name"] as? String == "lookup" && ["London", "Paris"].contains(args?["city"] ?? ""))
        print("Structured output and tool proposal passed.")
    }

    private static func checkEmbedding(_ model: String) throws {
        let providers = try call(["op": "acceleration.providers"], as: [String].self)
        let probe = try call(["op": "acceleration.probe", "acceleration": "auto",
                              "modelPath": model + "/model_quantized.onnx"], as: [String: String].self)
        precondition(providers.contains("cpu") && providers.contains(probe["provider"] ?? ""))
        func embedding(_ mode: String) throws -> [Double] {
            try call(["op": "embed", "modelPath": model, "acceleration": mode,
                      "text": "Bicycles travel free."], as: [Double].self)
        }
        let stats = try call(["op": "acceleration.benchmark", "workload": "embed",
                              "scratchPath": FileManager.default.temporaryDirectory.path,
                              "modelPath": model + "/model_quantized.onnx"], as: Object.self)
        guard let recommendation = stats["recommended"] as? String,
              providers.contains(recommendation) else { fatalError("Invalid benchmark provider") }
        print("Recommended provider for MiniLM", recommendation)
        let automatic = try embedding("auto")
        let cpu = try embedding("cpu")
        precondition(automatic.count == 384 && cpu.count == automatic.count)
        // The SDK returns unit vectors, so their dot product gives the cosine.
        let cosine = zip(automatic, cpu).map { $0 * $1 }.reduce(0, +)
        precondition(cosine > 0.99)
        print("Automatic placement and CPU parity passed.", probe["provider"] ?? "", cosine)
    }

    private static func checkRetrieval(_ model: String, root: String, reranker: String) throws {
        let base = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: base, withIntermediateDirectories: false)
        defer { try? FileManager.default.removeItem(at: base) }
        let database = base.appendingPathComponent("guide.sqlite")
        let text = base.appendingPathComponent("guide.txt")
        let email = "alex@example.com"
        let sample = "Account zeta+616. Contact Alex at \(email).\u{c}Bicycles travel free on weekend trains."
        try sample.write(to: text, atomically: true, encoding: .utf8)
        let extract = try call(["op": "document.extract", "filePath": text.path,
                                "redactPII": true, "redactTerms": ["zeta+616"], "modelRoot": root], as: Object.self)
        guard let pages = extract["pages"] as? [String], pages.count == 2,
              pages[0].contains("[REDACTED]"), !pages.joined().contains(email),
              !pages[0].contains("Alex"), !pages[0].contains("zeta") else {
            fatalError("Email masking or pagination failed")
        }
        var hybrid: Object = ["modelPath": model, "rerank": true]
        let index = try call(["op": "document.ingest", "databasePath": database.path,
                              "hybrid": hybrid, "id": "bikes", "reviewedPages": pages], as: Object.self)
        precondition(index["pages"] as? Int == 2)
        let bytes = try Data(contentsOf: database)
        precondition(bytes.range(of: Data(email.utf8)) == nil)
        if !reranker.isEmpty { hybrid["rerankerPath"] = reranker }
        let question = "Can I bring my bike at no charge on Saturdays?"
        let hit = try call(["op": "rag.answer", "databasePath": database.path, "hybrid": hybrid,
                            "question": question], as: Object.self)
        let sources = hit["sources"] as? [Object]
        precondition(sources?.count == 1 && sources?.first?["id"] as? String == "bikes")
        precondition((sources?.first?["metadata"] as? Object)?["page"] as? Int == 2)
        if !reranker.isEmpty { precondition(sources?.first?["rerankScore"] is NSNumber) }
        let miss = try call(["op": "rag.answer", "databasePath": database.path, "hybrid": hybrid,
                             "question": "Do children travel free?"], as: Object.self)
        precondition(miss["status"] as? String == "no_match")

        // Reopen the same index via React Native's handle-based retrieval path.
        let registry = MobileRetrieval()
        func retrieval(_ request: Object) throws -> String {
            try registry.executeRetrieval(request: encode(request), databaseDirectory: base.path)
        }
        let handle = try decode(retrieval(["op": "rag.open", "databasePath": database.lastPathComponent]), as: Int.self)
        let result = try retrieval(["op": "rag.answer", "handle": handle, "hybrid": hybrid,
                                    "question": question, "acceleration": "auto"])
        let mobile = try decode(result, as: Object.self)
        precondition(mobile["status"] as? String == "ok" && mobile["answer"] as? String == hit["answer"] as? String)
        _ = try retrieval(["op": "close", "handle": handle])
    }
}
