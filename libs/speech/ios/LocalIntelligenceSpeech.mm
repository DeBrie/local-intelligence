#import <React/RCTBridgeModule.h>

@interface RCT_EXTERN_MODULE(LocalIntelligenceSpeech, NSObject)

RCT_EXTERN_METHOD(speak:(NSString *)text
                  language:(NSString *)language
                  resolve:(RCTPromiseResolveBlock)resolve
                  reject:(RCTPromiseRejectBlock)reject)

RCT_EXTERN_METHOD(stop:(RCTPromiseResolveBlock)resolve
                  reject:(RCTPromiseRejectBlock)reject)

+ (BOOL)requiresMainQueueSetup { return NO; }

@end
