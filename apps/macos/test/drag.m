// Lets check.swift drag the lens without the pointer of the user. It loads this into the app with DYLD_INSERT_LIBRARIES.
#import <AppKit/AppKit.h>
#import <objc/runtime.h>
#import <QuartzCore/QuartzCore.h>
#include <time.h>

static NSString *const name = @"dev.chann.gukhanmun-lens.drag";
static NSPoint pointer;

@implementation NSEvent (Drag)
+ (NSPoint)draggedLocation { return pointer; }
@end

/// Takes the lens by its header, or by its right side, and moves the pointer by `x` and `y` in `steps`, one each 1/60 s.
/// Writes when each step began, how long the app took for it, and where the area of the lens was then.
static void drag(NSString *grip, double x, double y, int steps, NSString *log) {
    NSWindow *holder = nil;
    for (NSWindow *window in NSApp.windows)
        if (window.isVisible && window.level == NSStatusWindowLevel && !window.ignoresMouseEvents && window.frame.size.height > 60) holder = window;
    NSRect frame = holder.frame;
    NSPoint start = [grip isEqual:@"side"] ? NSMakePoint(NSMaxX(frame) - 2, NSMidY(frame)) : NSMakePoint(NSMidX(frame), NSMaxY(frame) - 14);
    void (^send)(NSEventType, int) = ^(NSEventType type, int step) {
        pointer = NSMakePoint(start.x + x * step / steps, start.y + y * step / steps);
        [holder sendEvent:[NSEvent mouseEventWithType:type location:[holder convertPointFromScreen:pointer] modifierFlags:0
            timestamp:NSProcessInfo.processInfo.systemUptime windowNumber:holder.windowNumber context:nil eventNumber:0
            clickCount:1 pressure:1]];
    };
    NSMutableString *lines = [NSMutableString string];
    send(NSEventTypeLeftMouseDown, 0);
    __block int step = 0;
    [NSRunLoop.mainRunLoop addTimer:[NSTimer timerWithTimeInterval:1.0 / 60 repeats:YES block:^(NSTimer *timer) {
        uint64_t begin = clock_gettime_nsec_np(CLOCK_UPTIME_RAW);
        send(NSEventTypeLeftMouseDragged, ++step);
        [CATransaction flush];
        uint64_t end = clock_gettime_nsec_np(CLOCK_UPTIME_RAW);
        [lines appendFormat:@"%.6f %.3f %g %g\n", begin / 1e9, (end - begin) / 1e6, NSMinX(holder.frame) + 5, NSMaxY(holder.frame) - 28];
        if (step < steps) return;
        [timer invalidate];
        send(NSEventTypeLeftMouseUp, steps);
        [lines writeToFile:log atomically:YES encoding:NSUTF8StringEncoding error:nil];
    }] forMode:NSRunLoopCommonModes];
}

__attribute__((constructor)) static void prepare(void) {
    method_exchangeImplementations(class_getClassMethod(NSEvent.class, @selector(mouseLocation)),
        class_getClassMethod(NSEvent.class, @selector(draggedLocation)));
    [NSDistributedNotificationCenter.defaultCenter addObserverForName:name object:nil queue:NSOperationQueue.mainQueue
        usingBlock:^(NSNotification *note) {
            NSArray<NSString *> *words = [note.object componentsSeparatedByString:@"|"];
            drag(words[0], words[1].doubleValue, words[2].doubleValue, words[3].intValue, words[4]);
        }];
}
