#include "local_intelligence.hpp"
#include <cassert>
#include <iostream>
#include <iomanip>
#include <sstream>

int main() {
    using local_intelligence::execute;
    if (local_intelligence::models().find("pp-ocrv4") == std::string::npos) return 1;
    try {
        execute("invalid");
        return 1;
    } catch (const std::runtime_error &) {}
    for (std::string line; std::getline(std::cin, line);) {
        // The parity runner emits compact JSON. The existing interoperability
        // suite also streams generated answers with a GGUF path.
        bool chat = line.find(R"("op":"chat")") != std::string::npos;
        bool generated = line.find(R"("rag.answer")") != std::string::npos &&
                         (line.find(R"("modelPath")") != std::string::npos ||
                          line.find(R"("modelRoot")") != std::string::npos);
        if (!chat && !generated) {
            std::cout << execute(line) << '\n';
            continue;
        }
        std::string text;
        auto result = execute(line, [&](std::string_view part) {
            text += part;
            return true;
        });
        if (text.empty()) return 1;
        if (chat) {
            // The chat fixture contains printable text, so JSON escaping matches std::quoted.
            std::ostringstream encoded;
            encoded << std::quoted(text);
            if (result != encoded.str()) return 1;
        }
        try {
            execute(line, [](std::string_view) { return false; });
            return 1;
        } catch (const std::runtime_error &error) {
            if (std::string(error.what()).find("cancelled") == std::string::npos) return 1;
        }
        try {
            execute(line, [](std::string_view) -> bool { throw std::logic_error("callback"); });
            return 1;
        } catch (const std::logic_error &) {}
        std::cout << result << '\n';
    }
}
