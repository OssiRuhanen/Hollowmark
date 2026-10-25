# Training image for scripts/ft/train.py: NVIDIA's PyTorch for GB10 (sm_121) with Unsloth on top.
# NVIDIA's torch is held fixed. PyPI's triton 3.8 comes in beside NVIDIA's 3.4: torch.compile
# then fails for some layers ("KernelMetadata has no attribute cluster_dims") and they run eager,
# yet this trains at ~800 tok/s. Putting NVIDIA's triton back and adding causal-conv1d made it
# compile and run four times slower (6 min a step against 1.5, Oct 25).
FROM nvcr.io/nvidia/pytorch:25.10-py3
ENV TORCH_CUDA_ARCH_LIST=12.1
RUN python -c "import importlib.metadata as m; print(f\"torch=={m.version('torch')}\")" > /held.txt \
 && pip install --no-cache-dir -c /held.txt "unsloth==2026.10.8" "unsloth_zoo==2026.10.8" flash-linear-attention hf_transfer
