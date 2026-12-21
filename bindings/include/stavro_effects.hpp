#pragma once
#include "stavro.hpp"
#include "stavro_effects.h"
#include <cmath>

namespace stavro {
struct FallSample { double offset, opacity; bool done; };
struct EffectSpan {
    double start;
    uint32_t duration;
    Easing curve;
    double moveEasy(double ms, double from, double to) const {
        double value=sg_effect_v1(ms,start,duration,static_cast<uint32_t>(curve),from,to);
        if(!std::isfinite(value)) throw std::invalid_argument("Invalid effect span");
        return value;
    }
    double fadeEasy(double ms, double from=0, double to=1) const {
        if(from<0 || from>1 || to<0 || to>1) throw std::invalid_argument("Invalid opacity");
        return moveEasy(ms,from,to);
    }
    // Extent for Painter::clipRect. Skip painting when empty.
    double wipeEasy(double ms, double extent) const {
        if(extent<0) throw std::invalid_argument("Invalid extent");
        return moveEasy(ms,0,extent);
    }
    double end() const { return start+duration; }
    FallSample fallAndFadeEasy(double ms, double height, uint32_t fadeMs) const {
        EffectSpan fade{start,fadeMs,curve};
        return {moveEasy(ms,-height,0),fade.fadeEasy(ms),ms>=end() && ms>=fade.end()};
    }
};
struct Sequence {
    double start;
    uint32_t interval;
    Sequence group(uint32_t index) const {
        return {start+double(index)*interval,interval};
    }
    EffectSpan span(uint32_t delay, uint32_t duration, Easing curve=Easing::Smooth,
                    uint32_t stagger=0, uint32_t index=0) const {
        return {start+delay+double(index)*stagger,duration,curve};
    }
};
}
