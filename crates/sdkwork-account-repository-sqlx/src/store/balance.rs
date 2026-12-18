use sdkwork_contract_service::CommerceServiceError;

/// Sums three decimal amount strings (available + frozen + pending).
pub fn sum_amount_strings(available: &str, frozen: &str, pending: &str) -> String {
    let sum = [available, frozen, pending]
        .iter()
        .filter_map(|value| value.trim().parse::<i128>().ok())
        .try_fold(0_i128, |acc, value| acc.checked_add(value))
        .unwrap_or(0);
    sum.to_string()
}

/// Validates that active lot remaining equals account available for points accounts.
pub fn validate_points_lot_balance_invariant(
    available_amount: &str,
    lot_remaining_total: i64,
) -> Result<(), CommerceServiceError> {
    let available = available_amount
        .trim()
        .parse::<i64>()
        .map_err(|_| CommerceServiceError::storage("available_amount is not a valid integer"))?;
    if available != lot_remaining_total {
        return Err(CommerceServiceError::storage(format!(
            "points lot invariant violated: available={available} lot_remaining={lot_remaining_total}"
        )));
    }
    Ok(())
}

/// Validates that the Token Bank lot composition matches the aggregate balance.
/// `remaining_amount` composes available and `reserved_amount` composes frozen.
pub fn validate_token_bank_lot_balance_invariant(
    available_amount: &str,
    frozen_amount: &str,
    lot_remaining_total: i64,
    lot_reserved_total: i64,
) -> Result<(), CommerceServiceError> {
    let available = available_amount
        .trim()
        .parse::<i64>()
        .map_err(|_| CommerceServiceError::storage("available_amount is not a valid integer"))?;
    let frozen = frozen_amount
        .trim()
        .parse::<i64>()
        .map_err(|_| CommerceServiceError::storage("frozen_amount is not a valid integer"))?;
    if available != lot_remaining_total || frozen != lot_reserved_total {
        return Err(CommerceServiceError::storage(format!(
            "token bank lot invariant violated: available={available} lot_remaining={lot_remaining_total} frozen={frozen} lot_reserved={lot_reserved_total}"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_bank_lot_composition_matches_available_and_frozen() {
        validate_token_bank_lot_balance_invariant("150", "50", 150, 50)
            .expect("matching composition");
        assert!(validate_token_bank_lot_balance_invariant("150", "50", 140, 60).is_err());
        assert!(validate_token_bank_lot_balance_invariant("150", "50", 150, 40).is_err());
    }

    #[test]
    fn token_bank_lot_composition_rejects_non_integer_amounts() {
        assert!(validate_token_bank_lot_balance_invariant("1.5", "0", 1, 0).is_err());
    }
}
