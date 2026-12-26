#import <React/RCTBridgeModule.h>

@interface RCT_EXTERN_MODULE(LocalIntelligenceOcr, NSObject)

RCT_EXTERN_METHOD(extractText:(NSString *)path
                  resolve:(RCTPromiseResolveBlock)resolve
                  reject:(RCTPromiseRejectBlock)reject)

+ (BOOL)requiresMainQueueSetup { return NO; }

@end
