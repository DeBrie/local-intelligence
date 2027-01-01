#pragma once
#include "local_intelligence.h"
#include <exception>
#include <functional>
#include <memory>
#include <stdexcept>
#include <string>
#include <string_view>

namespace local_intelligence {
using listener = std::function<bool(std::string_view)>;

// Fragments are borrowed for the duration of the callback only.
inline std::string execute(const std::string &request, const listener &on_delta = {}) {
    if (request.find('\0') != std::string::npos)
        throw std::invalid_argument("Unexpected NUL in JSON");

    struct State {
        const listener &callback;
        std::exception_ptr failure;
    } state{on_delta, {}};
    li_listener emit = [](const unsigned char *bytes, size_t length, void *context) noexcept -> int {
        auto &current = *static_cast<State *>(context);
        try {
            return current.callback({reinterpret_cast<const char *>(bytes), length});
        } catch (...) {
            current.failure = std::current_exception();
            return 0;
        }
    };
    char *raw = nullptr;
    int status = li_execute(request.c_str(), on_delta ? emit : nullptr, &state, &raw);
    std::unique_ptr<char, decltype(&li_free)> result(raw, li_free);
    if (state.failure) std::rethrow_exception(state.failure);
    if (status != 0) throw std::runtime_error(result.get());
    return result.get();
}

namespace detail {
inline std::string quoted_field(std::string_view value) {
    std::string out(1, '"');
    for (unsigned char c : value) {
        if (c < 32) throw std::invalid_argument("Control character in model argument");
        if (c == '"' || c == '\\') out += '\\';
        out += static_cast<char>(c);
    }
    return out + '"';
}
}

inline std::string models(const std::string &action = "list", std::string_view id = {},
                          std::string_view root = {}) {
    return execute(R"({"op":)" + detail::quoted_field("model." + action) +
                   R"(,"modelId":)" + detail::quoted_field(id) +
                   R"(,"modelRoot":)" + detail::quoted_field(root) + "}");
}
} // namespace local_intelligence
