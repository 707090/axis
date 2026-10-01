//! wgpu compute backend for HIT/MISS seed search.

use std::time::Instant;

use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;

use crate::search::{faces_for_mask, format_faces, mask_count, seed_bytes_from_key_words, try_hit_miss_mask};

const WORKGROUP: u32 = 256;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Params {
    batch_base: u32,
    batch_base_hi: u32,
    nonce0: u32,
    nonce1: u32,
    nonce2: u32,
    nonce3: u32,
    nonce4: u32,
    nonce5: u32,
    pattern_len: u32,
    _pad0: u32,
    _pad1: u32,
    _pad2: u32,
}

pub struct GpuSearch {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pipeline: wgpu::ComputePipeline,
    bind_group_layout: wgpu::BindGroupLayout,
    pattern_len: usize,
    mask_count: usize,
    found_buf: wgpu::Buffer,
    seeds_buf: wgpu::Buffer,
    found_staging: wgpu::Buffer,
    seeds_staging: wgpu::Buffer,
    /// Host mirror of claimed seeds; `None` until found.
    seeds: Vec<Option<[u8; 32]>>,
    previously_found: usize,
}

impl GpuSearch {
    pub fn new(pattern_len: usize) -> Result<Self, String> {
        let mask_count = mask_count(pattern_len);
        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: wgpu::Backends::all(),
            ..Default::default()
        });
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
        }))
        .ok_or_else(|| "no wgpu adapter (install Vulkan/Metal/DX12 GPU drivers, or pass --cpu)".to_string())?;

        let info = adapter.get_info();
        eprintln!("gen-hit-miss-seeds: GPU adapter {:?} ({:?})", info.name, info.backend);

        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("hit-miss-search"),
                required_features: wgpu::Features::empty(),
                required_limits: wgpu::Limits::default(),
                memory_hints: wgpu::MemoryHints::Performance,
            },
            None,
        ))
        .map_err(|e| format!("request_device: {e}"))?;

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("hit-miss-shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("hit-miss-bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: false },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: false },
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("hit-miss-pll"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });

        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("hit-miss-pipeline"),
            layout: Some(&pipeline_layout),
            module: &shader,
            entry_point: Some("main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            cache: None,
        });

        let found_size = (mask_count * std::mem::size_of::<u32>()) as u64;
        let seeds_size = (mask_count * 8 * std::mem::size_of::<u32>()) as u64;

        let found_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("found"),
            size: found_size,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let seeds_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("seeds"),
            size: seeds_size,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let found_staging = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("found-staging"),
            size: found_size,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let seeds_staging = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("seeds-staging"),
            size: seeds_size,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        // Clear found + seeds
        queue.write_buffer(&found_buf, 0, &vec![0u8; found_size as usize]);
        queue.write_buffer(&seeds_buf, 0, &vec![0u8; seeds_size as usize]);

        Ok(Self {
            device,
            queue,
            pipeline,
            bind_group_layout,
            pattern_len,
            mask_count,
            found_buf,
            seeds_buf,
            found_staging,
            seeds_staging,
            seeds: vec![None; mask_count],
            previously_found: 0,
        })
    }

    pub fn seeds(&self) -> &[Option<[u8; 32]>] {
        &self.seeds
    }

    pub fn found_count(&self) -> usize {
        self.seeds.iter().filter(|s| s.is_some()).count()
    }

    /// Run one batch of `batch_size` trials. Returns newly claimed masks this batch.
    pub fn run_batch(&mut self, batch_base: u64, nonce: &[u32; 6], batch_size: u32) -> Vec<u32> {
        let params = Params {
            batch_base: batch_base as u32,
            batch_base_hi: (batch_base >> 32) as u32,
            nonce0: nonce[0],
            nonce1: nonce[1],
            nonce2: nonce[2],
            nonce3: nonce[3],
            nonce4: nonce[4],
            nonce5: nonce[5],
            pattern_len: self.pattern_len as u32,
            _pad0: 0,
            _pad1: 0,
            _pad2: 0,
        };
        let params_buf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("params"),
            contents: bytemuck::bytes_of(&params),
            usage: wgpu::BufferUsages::UNIFORM,
        });

        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("hit-miss-bg"),
            layout: &self.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: params_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: self.found_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: self.seeds_buf.as_entire_binding(),
                },
            ],
        });

        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("hit-miss-enc") });
        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("hit-miss-pass"),
                timestamp_writes: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &bind_group, &[]);
            let groups = batch_size.div_ceil(WORKGROUP);
            pass.dispatch_workgroups(groups, 1, 1);
        }
        encoder.copy_buffer_to_buffer(&self.found_buf, 0, &self.found_staging, 0, self.found_staging.size());
        encoder.copy_buffer_to_buffer(&self.seeds_buf, 0, &self.seeds_staging, 0, self.seeds_staging.size());
        self.queue.submit(Some(encoder.finish()));

        let found_slice = self.found_staging.slice(..);
        let seeds_slice = self.seeds_staging.slice(..);
        found_slice.map_async(wgpu::MapMode::Read, |_| {});
        seeds_slice.map_async(wgpu::MapMode::Read, |_| {});
        let _ = self.device.poll(wgpu::Maintain::Wait);

        let found_data = found_slice.get_mapped_range();
        let seeds_data = seeds_slice.get_mapped_range();
        let found_flags: &[u32] = bytemuck::cast_slice(&found_data);
        let seed_words: &[u32] = bytemuck::cast_slice(&seeds_data);

        let mut newly = Vec::new();
        for mask in 0..self.mask_count {
            if found_flags[mask] == 0 || self.seeds[mask].is_some() {
                continue;
            }
            let base = mask * 8;
            let mut key = [0u32; 8];
            key.copy_from_slice(&seed_words[base..base + 8]);
            // Host-side verify against the same trial logic + full rand_chacha path.
            let got = try_hit_miss_mask(&key, self.pattern_len);
            assert_eq!(got, Some(mask as u32), "GPU claimed mask {mask} but CPU trial disagrees");
            let seed = seed_bytes_from_key_words(&key);
            let expected = faces_for_mask(mask as u32, self.pattern_len);
            assert_eq!(
                crate::search::dice_from_seed(seed, self.pattern_len),
                expected,
                "rand_chacha mismatch for mask {mask}"
            );
            self.seeds[mask] = Some(seed);
            newly.push(mask as u32);
        }

        drop(found_data);
        drop(seeds_data);
        self.found_staging.unmap();
        self.seeds_staging.unmap();

        let found_now = self.found_count();
        if found_now > self.previously_found {
            for &mask in &newly {
                let faces = faces_for_mask(mask, self.pattern_len);
                let hex: String = self.seeds[mask as usize].unwrap().iter().map(|b| format!("{b:02x}")).collect();
                eprintln!("found    mask {mask:4}/{}  faces=[{}]  seed={hex}", self.mask_count - 1, format_faces(&faces),);
            }
            self.previously_found = found_now;
        }
        newly
    }
}

pub fn search_all(pattern_len: usize, batch_size: u32, nonce: [u32; 6]) -> Result<Vec<[u8; 32]>, String> {
    let mask_count = mask_count(pattern_len);
    let mut gpu = GpuSearch::new(pattern_len)?;
    let wall = Instant::now();
    let mut batch_base: u64 = 0;
    let mut batches = 0u64;

    eprintln!("gen-hit-miss-seeds: GPU search length={pattern_len} masks={mask_count} batch_size={batch_size}");

    while gpu.found_count() < mask_count {
        let started = Instant::now();
        let newly = gpu.run_batch(batch_base, &nonce, batch_size);
        batches += 1;
        batch_base = batch_base.wrapping_add(u64::from(batch_size));
        eprintln!(
            "batch {batches}: +{} masks  total={}/{}  batch_elapsed={:.2?}  wall={:.2?}",
            newly.len(),
            gpu.found_count(),
            mask_count,
            started.elapsed(),
            wall.elapsed(),
        );
    }

    Ok(gpu.seeds().iter().map(|s| s.expect("all masks filled")).collect())
}
