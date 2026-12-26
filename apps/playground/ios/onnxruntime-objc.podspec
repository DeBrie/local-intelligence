# The upstream pod archive is unavailable. Use Microsoft's source release
# and the matching iOS framework distributed in its NuGet package.
Pod::Spec.new do |s|
  s.name = 'onnxruntime-objc'
  s.version = '1.20.0'
  s.summary = 'ONNX Runtime Objective-C API for iOS'
  s.homepage = 'https://github.com/microsoft/onnxruntime'
  s.author = 'Microsoft'
  s.license = { :type => 'MIT', :file => 'LICENSE' }
  s.platform = :ios, '15.0'
  s.source = {
    :http => "https://codeload.github.com/microsoft/onnxruntime/tar.gz/refs/tags/v#{s.version}",
    :type => :tgz,
    :sha256 => '5d0aaced52921b86f3f2b2eaac18cbfc96184d73e83baf2553c94d9d306c4de9'
  }
  s.prepare_command = <<-SH
    set -eu
    curl -fsSL --retry 2 https://api.nuget.org/v3-flatcontainer/microsoft.ml.onnxruntime/#{s.version}/microsoft.ml.onnxruntime.#{s.version}.nupkg -o runtime.zip
    echo '36dbafacb1bc532e92d02371bd70582a61105872561fc9982314854d1c7ebf72  runtime.zip' | shasum -a 256 -c -
    unzip -p runtime.zip runtimes/ios/native/onnxruntime.xcframework.zip > ios.zip
    unzip -q ios.zip
  SH
  s.static_framework = true
  s.vendored_frameworks = 'onnxruntime.xcframework'
  s.source_files = 'objectivec/*.{mm,h}', 'objectivec/include/*.h'
  s.exclude_files = 'objectivec/**/*{training,checkpoint}*'
  s.public_header_files = 'objectivec/include/*.h'
  s.compiler_flags = '-std=c++17 -fobjc-arc-exceptions -DSPM_BUILD'
  s.weak_frameworks = 'CoreML'
  s.libraries = 'c++'
end
