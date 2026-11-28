//! AlphaZero's joint data loss from paper.pdf, equation (1).
//! Regularization belongs to the parameter-owning learner.

use crate::Outcome;

#[derive(Debug)]
pub struct Loss {
    pub policy: f64,
    pub value: f64,
    pub logit_gradient: Vec<f64>,
    pub value_gradient: f64,
}

/// Inputs contain exactly the legal action rows in the recorded order. The
/// policy target is normalized visits, separate from action sampling temperature.
pub fn joint_loss(
    logits: &[f32],
    visits: &[u32],
    value: f32,
    outcome: Outcome,
) -> Result<Loss, String> {
    if logits.len() != visits.len()
        || logits.is_empty()
        || logits.iter().any(|x| !x.is_finite())
        || !(-1.0..=1.0).contains(&value)
    {
        return Err("invalid policy/value training rows".into());
    }
    let sum_visits = visits.iter().map(|&n| u64::from(n)).sum::<u64>();
    if sum_visits == 0 {
        return Err("policy target has no visits".into());
    }
    let shift = f64::from(logits.iter().copied().fold(f32::NEG_INFINITY, f32::max));
    let log_normalizer = logits
        .iter()
        .map(|&logit| (f64::from(logit) - shift).exp())
        .sum::<f64>()
        .ln();
    let mut policy = 0.0;
    let mut gradients = Vec::with_capacity(logits.len());
    for (&logit, &count) in logits.iter().zip(visits) {
        let target = f64::from(count) / sum_visits as f64;
        let log_prediction = f64::from(logit) - shift - log_normalizer;
        policy -= target * log_prediction;
        gradients.push(log_prediction.exp() - target);
    }
    let residual = f64::from(value) - f64::from(outcome as i8);
    Ok(Loss {
        policy,
        value: residual * residual,
        logit_gradient: gradients,
        value_gradient: 2.0 * residual,
    })
}
