#include "stavro.h"
#include "stavro_overlay.h"
#include <cassert>
int main(){
    auto id=sg_create(1);
    assert(id && sg_overlay_v1(id,7)==-2); // no native destination
    assert(sg_overlay_v1(id,8)<0);
    assert(sg_overlay_v1(0,1)<0);
    sg_destroy(id);
}
