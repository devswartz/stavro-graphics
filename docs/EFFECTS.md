# Animation spans

Include `stavro_effects.hpp` alongside the ABI 1 SDK with `sg_effect_v1`. Pass elapsed milliseconds relative to the start of the whole sequence. Use the same timestamp for every item in a frame.

```cpp
auto group = stavro::Sequence{0, 850}.group(row);
auto gap = group.span(0, 220).moveEasy(ms, 0, 36);
auto width = group.span(100, 350, stavro::Easing::Linear).wipeEasy(ms, 480);
auto item = group.span(180, 300, stavro::Easing::Smooth, 45, index);
auto pose = item.fallAndFadeEasy(ms, 24, 200);
```

Use gap as a layout offset and width as a reveal extent. Skip empty clips. Add pose.offset to the destination y and multiply the original alpha by pose.opacity. Items sharing an index start together. Group spacing can be shorter than the longest child to overlap groups. Choose a longer interval to hold the completed pose. The application decides when to stop requesting frames.

A span holds its initial value before start and its final value at and after end. Zero duration steps at start. The combined pose finishes after both travel and opacity settle. Replaying a timestamp is deterministic. For standalone fades use fadeEasy with endpoints in [0,1]. The C function takes elapsed time, nonnegative start, duration, easing, from and to. Invalid samples return NaN. The wrapper throws std::invalid_argument.
