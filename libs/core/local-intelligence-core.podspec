require "json"

package = JSON.parse(File.read(File.join(__dir__, "package.json")))

Pod::Spec.new do |s|
  s.name            = "local-intelligence-core"
  s.version         = package["version"]
  s.summary         = package["description"]
  s.description     = package["description"]
  s.homepage        = package["homepage"]
  s.license         = package["license"]
  s.platforms       = { :ios => "15.0" }
  s.author          = package["author"]
  s.source          = { :git => package["repository"]["url"], :tag => "v#{s.version}" }

  bindings = 'dist/mobile/host/local_intelligence_mobile.swift'
  framework = 'dist/mobile/ios/LocalIntelligence.xcframework'
  # npm ships both artifacts. Only run Cargo for a source checkout.
  rust = File.expand_path('../../rust', __dir__)
  build = File.join(rust, 'mobile/build.sh')
  checkout = File.basename(File.dirname(__dir__)) == 'libs' && File.file?(build)
  manifest = File.join(__dir__, framework, 'Info.plist')
  missing = !File.file?(manifest) || !File.file?(File.join(__dir__, bindings))
  stale = checkout && !missing && Dir.glob(
    File.join(rust, '{Cargo.*,mobile/build.sh,sdk/src/*.json,{mobile,sdk,runtime,retrieval,tokenizer}/{Cargo.toml,build.rs,src/**/*.rs}}')
  ).any? { |file| File.mtime(file) > File.mtime(manifest) }
  mode = File.join(__dir__, 'dist/mobile/ios/gguf-mode')
  built_gguf = File.file?(mode) ? File.read(mode).strip : '0'
  vlm_mode = File.join(__dir__, 'dist/mobile/ios/vlm-mode')
  built_vlm = File.file?(vlm_mode) ? File.read(vlm_mode).strip : '0'
  vlm = ENV.fetch('LI_MOBILE_VLM', '0')
  gguf = ENV.fetch('LI_MOBILE_GGUF', '0')
  gguf = '1' if vlm == '1' && gguf == '0'
  changed_mode = checkout && (built_gguf != gguf || built_vlm != vlm)
  if missing || stale || changed_mode
    unless checkout && system('bash', build, 'ios')
      raise 'Missing Local Intelligence Rust artifacts. Run rust/mobile/build.sh ios in the source checkout or reinstall @local-intelligence/core.'
    end
  end

  s.source_files = "ios/**/*.{h,m,mm,swift}", bindings
  runtime_version = '1.20.0'
  runtime = "dist/ort/#{runtime_version}/onnxruntime.xcframework"
  unless File.file?(File.join(__dir__, runtime, 'Info.plist'))
    unless system('bash', File.join(__dir__, 'ios/prepare-onnxruntime.sh'), runtime_version)
      raise 'Failed to prepare the ONNX Runtime iOS framework'
    end
  end
  s.vendored_frameworks = framework, runtime
  s.preserve_paths = "dist/ort/#{runtime_version}/LICENSE"
  s.weak_frameworks = 'CoreML'
  s.frameworks = 'Accelerate', 'Metal', 'MetalKit'
  s.libraries = 'c++'
  install_modules_dependencies(s)
end
