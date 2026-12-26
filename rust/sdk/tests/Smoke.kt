import uniffi.local_intelligence_sdk.execute

fun main() {
    generateSequence(::readLine).forEach { println(execute(it)) }
}
