// The class whose methods both programs call (calls.fdg and calls.m link this same file): the methods do next to
// nothing, so the time is that of the call. Each is written in C and added through the Objective-C runtime.
#include <objc/objc.h>
#include <objc/runtime.h>
#include <stdint.h>

typedef struct {
    uint64_t location, length;
} Range;

id objc_retain(id);
id objc_autoreleaseReturnValue(id);

static uint64_t none(id self, SEL s) { return 1; }
static uint64_t object(id self, SEL s, id a) { return a == self; }
static double numbers(id self, SEL s, int64_t i, double x, int64_t j, double y) { return (double)(i - j) + x * y; }
static Range range(id self, SEL s) { return (Range){1, 2}; }
// as a method compiled by clang returns an object it does not own: autoreleased, unless the caller takes it over
static id same(id self, SEL s) { return objc_autoreleaseReturnValue(objc_retain(self)); }

// An instance of BenchTarget, +1
void *bench_target(void) {
    Class c = objc_allocateClassPair(objc_getClass("NSObject"), "BenchTarget", 0);
    class_addMethod(c, sel_registerName("none"), (IMP)none, "Q@:");
    class_addMethod(c, sel_registerName("object:"), (IMP)object, "Q@:@");
    class_addMethod(c, sel_registerName("int:x:int:y:"), (IMP)numbers, "d@:qdqd");
    class_addMethod(c, sel_registerName("range"), (IMP)range, "{Range=QQ}@:");
    class_addMethod(c, sel_registerName("same"), (IMP)same, "@@:");
    objc_registerClassPair(c);
    return class_createInstance(c, 0);
}
