import uniffi.local_intelligence_sdk.*

fun main() {
    generateSequence(::readLine).forEach { request ->
        if (request.contains("\"modelPath\"")) {
            val deltas = StringBuilder()
            val result = stream(request, object : DeltaListener {
                override fun onDelta(delta: String): Boolean {
                    deltas.append(delta)
                    return true
                }
            })
            check(deltas.isNotEmpty())
            println(result)
        } else println(execute(request))
    }
}
