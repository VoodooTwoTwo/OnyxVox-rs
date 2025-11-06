use crate::audio::AudioCaptureConfig;
use anyhow::{anyhow, Result};
use ndarray::Array2;
use std::f32::consts::PI;

/// Contract for transforming PCM frames into model ready features.
pub trait FeatureExtractor: Send + Sync {
    /// Transforms a single-channel PCM buffer into a 2-D tensor.
    fn extract(&self, frame: &[f32]) -> Result<Array2<f32>>;
}

/// Configuration for the provided mel-spectrogram extractor.
#[derive(Clone, Debug)]
pub struct MelSpectrogramConfig {
    pub mel_bins: usize,
    pub fft_size: usize,
    pub low_freq: f32,
    pub high_freq: f32,
    pub sample_rate_hz: u32,
}

impl MelSpectrogramConfig {
    pub fn from_capture(config: &AudioCaptureConfig) -> Self {
        Self {
            mel_bins: 64,
            fft_size: config.frame_length,
            low_freq: 80.0,
            high_freq: (config.sample_rate_hz / 2) as f32,
            sample_rate_hz: config.sample_rate_hz,
        }
    }
}

/// Lightweight mel filter bank extractor implemented without external FFT
/// dependencies. This intentionally keeps the math simple to remain usable as
/// reference code for NNAPI accelerated deployments.
#[derive(Clone, Debug)]
pub struct MelSpectrogram {
    config: MelSpectrogramConfig,
    window: Vec<f32>,
    filter_bank: Vec<Vec<f32>>,
}

impl MelSpectrogram {
    pub fn new(config: MelSpectrogramConfig) -> Result<Self> {
        if config.mel_bins == 0 {
            return Err(anyhow!("mel_bins must be greater than zero"));
        }
        if config.fft_size == 0 {
            return Err(anyhow!("fft_size must be greater than zero"));
        }

        let window = hann_window(config.fft_size);
        let filter_bank = mel_filter_bank(
            config.mel_bins,
            config.fft_size,
            config.sample_rate_hz,
            config.low_freq,
            config.high_freq,
        );

        Ok(Self {
            config,
            window,
            filter_bank,
        })
    }
}

impl FeatureExtractor for MelSpectrogram {
    fn extract(&self, frame: &[f32]) -> Result<Array2<f32>> {
        if frame.len() != self.config.fft_size {
            return Err(anyhow!(
                "unexpected frame length: got {}, expected {}",
                frame.len(),
                self.config.fft_size
            ));
        }

        let mut spectrum = power_spectrum(frame, &self.window);
        apply_filter_bank(&mut spectrum, &self.filter_bank);

        Ok(Array2::from_shape_vec((1, self.config.mel_bins), spectrum)?)
    }
}

fn hann_window(size: usize) -> Vec<f32> {
    (0..size)
        .map(|n| (PI * n as f32 / (size - 1) as f32).sin().powi(2))
        .collect()
}

fn power_spectrum(frame: &[f32], window: &[f32]) -> Vec<f32> {
    let mut real = vec![0f32; frame.len()];
    let mut imag = vec![0f32; frame.len()];

    for (i, sample) in frame.iter().enumerate() {
        real[i] = sample * window[i];
    }

    let n = frame.len();
    // Naive discrete Fourier transform. This is intentionally kept simple to
    // avoid adding heavy FFT dependencies while remaining accurate enough for
    // example purposes.
    for k in 0..n {
        let mut re = 0f32;
        let mut im = 0f32;
        for (n_idx, sample) in real.iter().enumerate() {
            let angle = 2.0 * PI * k as f32 * n_idx as f32 / n as f32;
            re += sample * angle.cos();
            im -= sample * angle.sin();
        }
        real[k] = re;
        imag[k] = im;
    }

    real.iter()
        .zip(imag.iter())
        .map(|(re, im)| re.powi(2) + im.powi(2) + 1e-12)
        .collect()
}

fn mel_filter_bank(
    mel_bins: usize,
    fft_size: usize,
    sample_rate: u32,
    low_freq: f32,
    high_freq: f32,
) -> Vec<Vec<f32>> {
    let low_mel = hz_to_mel(low_freq);
    let high_mel = hz_to_mel(high_freq);
    let mel_points: Vec<f32> = (0..mel_bins + 2)
        .map(|i| low_mel + (high_mel - low_mel) * i as f32 / (mel_bins + 1) as f32)
        .collect();
    let hz_points: Vec<f32> = mel_points.iter().map(|m| mel_to_hz(*m)).collect();

    let bin = |freq: f32| -> usize {
        ((fft_size as f32 + 1.0) * freq / sample_rate as f32).floor() as usize
    };

    let mut filters = vec![vec![0f32; fft_size / 2 + 1]; mel_bins];
    for m in 1..mel_points.len() - 1 {
        let f_m_minus = bin(hz_points[m - 1]);
        let f_m = bin(hz_points[m]);
        let f_m_plus = bin(hz_points[m + 1]);

        for k in f_m_minus..f_m {
            let weight = (k as f32 - f_m_minus as f32) / (f_m as f32 - f_m_minus as f32);
            if k < filters[m - 1].len() {
                filters[m - 1][k] = weight;
            }
        }
        for k in f_m..f_m_plus {
            let weight = (f_m_plus as f32 - k as f32) / (f_m_plus as f32 - f_m as f32);
            if k < filters[m - 1].len() {
                filters[m - 1][k] = filters[m - 1][k].max(weight);
            }
        }
    }

    filters
}

fn apply_filter_bank(spectrum: &mut Vec<f32>, filter_bank: &[Vec<f32>]) {
    let mut filtered = vec![0f32; filter_bank.len()];

    for (m, filter) in filter_bank.iter().enumerate() {
        let energy = spectrum
            .iter()
            .zip(filter.iter())
            .map(|(spec, weight)| spec * weight)
            .sum::<f32>();
        filtered[m] = energy.ln();
    }

    spectrum.clear();
    spectrum.extend_from_slice(&filtered);
}

fn hz_to_mel(freq: f32) -> f32 {
    2595.0 * (1.0 + freq / 700.0).log10()
}

fn mel_to_hz(mel: f32) -> f32 {
    700.0 * (10f32.powf(mel / 2595.0) - 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mel_spectrogram_produces_expected_shape() {
        let config = AudioCaptureConfig::speech_default();
        let mel_config = MelSpectrogramConfig::from_capture(&config);
        let extractor = MelSpectrogram::new(mel_config).unwrap();
        let frame = vec![0.0f32; config.frame_length];
        let features = extractor.extract(&frame).unwrap();
        assert_eq!(features.shape(), &[1, extractor.config.mel_bins]);
    }
}
