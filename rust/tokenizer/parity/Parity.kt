import uniffi.local_intelligence_mobile.MobileTokenizer
import com.localintelligence.core.WordPieceTokenizer
import java.io.File

fun main(args: Array<String>) {
    val cases = File(args[0]).readLines()
    for (path in args.drop(1)) {
        val native = WordPieceTokenizer(File(path))
        val shared = MobileTokenizer.load(path)
        fun compare(text: String, length: Int, special: Boolean) {
            val expected = native.tokenize(text, length, special)
            val result = shared.encode(text, length.toUInt(), special)
            check(result.inputIds.toIntArray().contentEquals(expected.inputIds)) { "IDs for $text" }
            check(result.attentionMask.toIntArray().contentEquals(expected.attentionMask))
            check(result.tokenToCharStart.toIntArray().contentEquals(expected.tokenToCharStart))
            check(result.tokenToCharEnd.toIntArray().contentEquals(expected.tokenToCharEnd))
            check(result.tokenCount.toInt() == expected.tokenCount)
        }
        for (line in cases) {
            val (length, special, text) = line.split('\t')
            compare(text, length.toInt(), special.toBoolean())
        }
        compare("", 5, true)
        val text = "hello ".repeat(511)
        compare(text, 513, true)
        check(shared.encode(text, 513u, true).tokenCount == 513u)
        shared.close()
        println("Kotlin parity passed for $path")
    }
}
