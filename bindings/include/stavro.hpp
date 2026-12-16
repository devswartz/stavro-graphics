#pragma once
#include "stavro.h"
#include <stdexcept>
namespace stavro {
class Context final {
    SGContext id = sg_create(1);
public:
    Context() { if (!id) throw std::runtime_error("SDK ABI mismatch"); }
    ~Context() { sg_destroy(id); }
    Context(const Context&) = delete;
    Context& operator=(const Context&) = delete;
    SGContext handle() const { return id; }
};
}
