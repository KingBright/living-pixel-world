//! Atomic, multi-stack resource transfers. There is no event-mediated debit/credit pair.
use crate::{content::Catalog, types::{Inventory, ItemId}, Error, Result};

/// Aggregate repeated inputs before validation so two rows cannot spend the same stack twice.
pub fn quantities(rows: &[(ItemId, u32)]) -> Result<Inventory> {
    let mut cost = Inventory::default();
    for &(item, amount) in rows {
        if amount == 0 { return Err(Error::invalid("resource amounts must be positive")); }
        cost.add(item, amount)?;
    }
    Ok(cost)
}

/// Build a bounded candidate using only the affected inventories. Errors mutate neither owner.
pub fn transfer_all(source: &mut Inventory, target: &mut Inventory, cost: &Inventory) -> Result<()> {
    let mut debit = source.clone();
    let mut credit = target.clone();
    for (&item, &amount) in &cost.stacks {
        if amount == 0 { return Err(Error::invalid("zero-sized transfer entry")); }
        debit.remove(item, amount)?;
        credit.add(item, amount)?;
    }
    *source = debit;
    *target = credit;
    Ok(())
}

pub fn named_cost(catalog: &Catalog, rows: &[(&str, u32)]) -> Result<Inventory> {
    let rows: Vec<_> = rows.iter().map(|&(key, count)| Ok((catalog.item_id(key)?, count)))
        .collect::<Result<_>>()?;
    quantities(&rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn duplicate_inputs_are_aggregated_before_spending() {
        let cost = quantities(&[(1, 3), (1, 3)]).unwrap();
        assert_eq!(cost.count(1), 6);
        let mut source = quantities(&[(1, 5)]).unwrap();
        let mut target = Inventory::default();
        let before = (source.clone(), target.clone());
        assert!(transfer_all(&mut source, &mut target, &cost).is_err());
        assert_eq!((source, target), before);
    }
    #[test]
    fn late_credit_overflow_rolls_back_every_stack() {
        let cost = quantities(&[(1, 2), (2, 1)]).unwrap();
        let mut source = cost.clone();
        let mut target = quantities(&[(2, u32::MAX)]).unwrap();
        let before = (source.clone(), target.clone());
        assert!(transfer_all(&mut source, &mut target, &cost).is_err());
        assert_eq!((source, target), before);
    }
    #[test]
    fn successful_transfer_has_two_owners_and_no_minted_units() {
        let mut source = quantities(&[(4, 9), (8, 3)]).unwrap();
        let mut target = quantities(&[(4, 1)]).unwrap();
        let cost = quantities(&[(4, 7), (8, 3)]).unwrap();
        transfer_all(&mut source, &mut target, &cost).unwrap();
        assert_eq!((source.count(4), target.count(4)), (2, 8));
        assert_eq!((source.count(8), target.count(8)), (0, 3));
    }
}
