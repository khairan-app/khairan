// The sound engine of iOS and watchOS reports some failures as Objective-C exceptions (`installTap` when a headset changed the
// format under it), which Swift's do/catch does not see: the app would end, and the recording with it. A copy of the Mac's
// (audio/KhairanAudio, `KhairanObjCExceptionCatcher`), whose package is for the Mac only and brings the speech models.

#import <Foundation/Foundation.h>

NS_ASSUME_NONNULL_BEGIN

/// Runs `block` and turns an Objective-C exception it raises into an NSError.
@interface KhairanCatcher : NSObject
+ (BOOL)catchingBlock:(NS_NOESCAPE void (^)(void))block error:(NSError *_Nullable *_Nullable)error NS_SWIFT_NAME(catching(_:));
@end

NS_ASSUME_NONNULL_END
