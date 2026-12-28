Pod::Spec.new do |s|
  s.name = 'local_intelligence'
  s.version = 'PACKAGE_VERSION'
  s.homepage = 'https://github.com/DeBrie/local-intelligence'
  s.summary = 'Local Intelligence native runtime for Dart FFI'
  s.license = { :type => 'MIT', :file => '../LICENSE' }
  s.author = 'Local Intelligence'
  s.source = { :path => '.' }
  s.platform = :ios, '15.0'
  s.static_framework = true
  s.vendored_frameworks = 'local_intelligence/local_intelligence_sdkFFI.xcframework', 'local_intelligence/onnxruntime.xcframework'
  s.frameworks = 'CoreML', 'Accelerate', 'Metal', 'MetalKit'
  s.libraries = 'c++'
  # Dart resolves entry points dynamically. Keep them even with dead stripping.
  s.user_target_xcconfig = {
    'OTHER_LDFLAGS' => '$(inherited) -Wl,-u,_li_execute -Wl,-u,_li_free'
  }
end
