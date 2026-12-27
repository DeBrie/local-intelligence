"""Public Python interface for the native Local Intelligence SDK."""
from importlib.metadata import PackageNotFoundError, distribution
import os


def _configure_runtime():
    """Use only the installed wheel's library, never search the current directory."""
    if "ORT_DYLIB_PATH" in os.environ:
        return
    try:
        wheel = distribution("onnxruntime")
    except PackageNotFoundError:
        return
    for path in wheel.files or ():
        if str(path.parent) == "onnxruntime/capi" and (
            path.name.startswith("libonnxruntime.so.")
            or (path.name.startswith("libonnxruntime.") and path.name.endswith(".dylib"))
        ):
            library = wheel.locate_file(path)
            if library.is_file():
                os.environ["ORT_DYLIB_PATH"] = str(library.resolve())
                return


_configure_runtime()
from .local_intelligence_sdk import execute, models, stream  # noqa: E402

__all__ = ["execute", "models", "stream"]
