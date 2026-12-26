#import <React/RCTBridgeModule.h>

@interface RCT_EXTERN_MODULE(LocalIntelligenceVision, NSObject)

RCT_EXTERN_METHOD(classifyImage:(NSString *)path
                  resolve:(RCTPromiseResolveBlock)resolve
                  reject:(RCTPromiseRejectBlock)reject)

RCT_EXTERN_METHOD(detectObjects:(NSString *)path
                  modelPath:(NSString *)modelPath
                  resolve:(RCTPromiseResolveBlock)resolve
                  reject:(RCTPromiseRejectBlock)reject)

+ (BOOL)requiresMainQueueSetup { return NO; }

@end
