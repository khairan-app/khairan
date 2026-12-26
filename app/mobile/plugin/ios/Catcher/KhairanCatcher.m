#import "KhairanCatcher.h"

@implementation KhairanCatcher

+ (BOOL)catchingBlock:(NS_NOESCAPE void (^)(void))block error:(NSError *_Nullable *_Nullable)error {
    @try {
        block();
        return YES;
    } @catch (NSException *exception) {
        if (error) {
            NSString *description = [NSString stringWithFormat:@"%@: %@", exception.name, exception.reason ?: @"(no reason)"];
            *error = [NSError errorWithDomain:@"KhairanCatcher" code:1 userInfo:@{NSLocalizedDescriptionKey: description}];
        }
        return NO;
    }
}

@end
