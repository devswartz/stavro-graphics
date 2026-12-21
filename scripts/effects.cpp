#include "stavro_effects.hpp"
#include <cassert>
#include <cmath>
using namespace stavro;
int main(){
    assert(sg_abi()==1);
    // One group every 850ms, with coincident items sharing a stagger index.
    Sequence lines{0,850};
    auto line=lines.group(1);
    auto gap=line.span(0,220);
    auto reveal=line.span(100,350, Easing::Linear);
    auto drop=line.span(180,300,Easing::Linear,45,2);
    assert(gap.moveEasy(960,20,60)==40);
    assert(reveal.wipeEasy(1125,600)==300);
    assert(drop.fadeEasy(1119)==0);
    auto pair=drop.fallAndFadeEasy(1220,24,200);
    assert(pair.opacity==0.5 && std::abs(pair.offset+16)<1e-9);
    assert(!pair.done && drop.fallAndFadeEasy(1420,24,200).done);
    assert(!drop.fallAndFadeEasy(1420,24,400).done);
    assert(drop.fallAndFadeEasy(1520,24,400).opacity==1);
    assert(drop.fadeEasy(1270,1,0)==0.5);
    assert(drop.fadeEasy(1120)==0 && drop.fadeEasy(1420)==1);
    assert(line.span(0,0).fadeEasy(850)==1);
    assert(line.span(0,0).fadeEasy(849)==0);
    assert(line.span(0,200,Easing::EaseOut).fadeEasy(950)==0.875);
    assert(std::isnan(sg_effect_v1(NAN,0,100,0,0,1)));
    assert(std::isnan(sg_effect_v1(0,0,10,3,0,1)));
}
