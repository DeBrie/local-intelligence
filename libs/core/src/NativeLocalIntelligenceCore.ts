import type { TurboModule } from 'react-native';
import { TurboModuleRegistry } from 'react-native';

export interface Spec extends TurboModule {
  initialize(config: string): Promise<boolean>;

  executeLocal(request: string, streamId: string): Promise<string>;

  cancelLocal(streamId: string): void;

  executeRetrieval(request: string): Promise<string>;

  getDeviceCapabilities(): Promise<string>;

  getModelStatus(modelId: string): Promise<string>;

  downloadModel(modelId: string): Promise<string>;

  cancelDownload(modelId: string): Promise<boolean>;

  deleteModel(modelId: string): Promise<boolean>;

  clearModelCache(): Promise<boolean>;

  hasBundledModel(modelId: string): Promise<boolean>;
  getLocalModelMetadata(modelId: string): Promise<string>;

  getCacheSize(): Promise<number>;

  addListener(eventName: string): void;

  removeListeners(count: number): void;
}

export default TurboModuleRegistry.getEnforcing<Spec>('LocalIntelligenceCore');
