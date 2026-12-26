#import <React/RCTBridgeModule.h>
#import <React/RCTEventEmitter.h>

@interface RCT_EXTERN_MODULE(LocalIntelligenceChat, RCTEventEmitter)

RCT_EXTERN_METHOD(generate:(NSString *)id
                  prompt:(NSString *)prompt
                  modelPath:(NSString *)modelPath
                  stream:(BOOL)stream
                  resolve:(RCTPromiseResolveBlock)resolve
                  reject:(RCTPromiseRejectBlock)reject)

RCT_EXTERN_METHOD(cancel:(NSString *)id)

+ (BOOL)requiresMainQueueSetup { return NO; }

@end
