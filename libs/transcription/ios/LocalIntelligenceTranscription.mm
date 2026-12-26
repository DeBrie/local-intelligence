#import <React/RCTBridgeModule.h>

@interface RCT_EXTERN_MODULE(LocalIntelligenceTranscription, NSObject)

RCT_EXTERN_METHOD(transcribe:(NSString *)path
                  language:(NSString *)language
                  modelPath:(NSString *)modelPath
                  resolve:(RCTPromiseResolveBlock)resolve
                  reject:(RCTPromiseRejectBlock)reject)

+ (BOOL)requiresMainQueueSetup { return NO; }

@end
