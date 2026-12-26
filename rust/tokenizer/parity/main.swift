import Foundation

let cases = try String(contentsOfFile: CommandLine.arguments[1], encoding: .utf8)
for path in CommandLine.arguments.dropFirst(2) {
    let url = URL(fileURLWithPath: path)
    let native = try WordPieceTokenizer(vocabFile: url)
    let shared = try MobileTokenizer.load(path: path)
    func compare(_ text: String, _ length: Int, _ special: Bool) throws {
        let expected = try native.tokenize(text: text, maxLength: length, addSpecialTokens: special)
        let result = try shared.encode(text: text, maxLength: UInt32(length), addSpecialTokens: special)
        precondition(result.inputIds.map(Int.init) == expected.inputIds, "IDs for \(text)")
        precondition(result.attentionMask.map(Int.init) == expected.attentionMask)
        precondition(result.tokenToCharStart.map(Int.init) == expected.tokenToCharStart)
        precondition(result.tokenToCharEnd.map(Int.init) == expected.tokenToCharEnd)
        precondition(Int(result.tokenCount) == expected.tokenCount)
    }
    for line in cases.split(separator: "\n") {
        let fields = line.split(separator: "\t")
        try compare(String(fields[2]), Int(fields[0])!, fields[1] == "true")
    }
    try compare("", 5, true)
    // The old PII guard used a spare slot to detect excess tokens.
    let text = String(repeating: "hello ", count: 511)
    try compare(text, 513, true)
    let result = try shared.encode(text: text, maxLength: 513, addSpecialTokens: true)
    precondition(result.tokenCount == 513)
    print("Swift parity passed for \(path)")
}
