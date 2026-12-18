// Bank ledger: applies transactions to accounts, rejects bad ones with typed errors, prints balances.
use std::collections::HashMap;
use std::fmt;

#[derive(Debug, Clone, PartialEq)]
enum Kind {
    Deposit,
    Withdraw,
    Transfer(String),
}

#[derive(Debug)]
enum LedgerError {
    UnknownAccount(String),
    Insufficient { account: String, needed: i64, available: i64 },
    BadAmount(i64),
    Frozen(String),
}

impl fmt::Display for LedgerError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            LedgerError::UnknownAccount(a) => write!(f, "unknown account {}", a),
            LedgerError::Insufficient { account, needed, available } => {
                write!(f, "{} needs {} but has {}", account, needed, available)
            }
            LedgerError::BadAmount(n) => write!(f, "bad amount {}", n),
            LedgerError::Frozen(a) => write!(f, "account {} is frozen", a),
        }
    }
}

struct Account {
    owner: String,
    balance: i64,
    frozen: bool,
    history: Vec<i64>,
}

struct Ledger {
    accounts: HashMap<String, Account>,
}

impl Ledger {
    fn new() -> Self {
        Ledger { accounts: HashMap::new() }
    }

    fn open(&mut self, id: &str, owner: &str, balance: i64) {
        let acc = Account { owner: owner.to_string(), balance, frozen: false, history: vec![balance] };
        self.accounts.insert(id.to_string(), acc);
    }

    fn get_mut(&mut self, id: &str) -> Result<&mut Account, LedgerError> {
        let acc = self.accounts.get_mut(id).ok_or_else(|| LedgerError::UnknownAccount(id.to_string()))?;
        if acc.frozen {
            return Err(LedgerError::Frozen(id.to_string()));
        }
        Ok(acc)
    }

    fn apply(&mut self, id: &str, kind: &Kind, amount: i64) -> Result<i64, LedgerError> {
        if amount <= 0 {
            return Err(LedgerError::BadAmount(amount));
        }
        match kind {
            Kind::Deposit => {
                let acc = self.get_mut(id)?;
                acc.balance += amount;
                acc.history.push(acc.balance);
                Ok(acc.balance)
            }
            Kind::Withdraw => {
                let acc = self.get_mut(id)?;
                if acc.balance < amount {
                    return Err(LedgerError::Insufficient { account: id.to_string(), needed: amount, available: acc.balance });
                }
                acc.balance -= amount;
                acc.history.push(acc.balance);
                Ok(acc.balance)
            }
            Kind::Transfer(to) => {
                self.get_mut(to)?;
                let left = self.apply(id, &Kind::Withdraw, amount)?;
                self.apply(to, &Kind::Deposit, amount)?;
                Ok(left)
            }
        }
    }
}

fn main() {
    let mut ledger = Ledger::new();
    ledger.open("A1", "Ann", 500);
    ledger.open("B2", "Ben", 120);
    ledger.open("C3", "Cid", 0);
    ledger.accounts.get_mut("C3").unwrap().frozen = true;

    let txs = vec![
        ("A1", Kind::Deposit, 250),
        ("B2", Kind::Withdraw, 200),
        ("A1", Kind::Transfer("B2".to_string()), 300),
        ("B2", Kind::Withdraw, 200),
        ("D4", Kind::Deposit, 10),
        ("A1", Kind::Withdraw, -5),
        ("B2", Kind::Transfer("C3".to_string()), 10),
        ("A1", Kind::Withdraw, 450),
    ];
    let mut failed = 0;
    for (i, (id, kind, amount)) in txs.iter().enumerate() {
        match ledger.apply(id, kind, *amount) {
            Ok(balance) => println!("#{} {} {:?} {} -> {}", i + 1, id, kind, amount, balance),
            Err(e) => {
                failed += 1;
                println!("#{} rejected: {}", i + 1, e);
            }
        }
    }
    let mut ids: Vec<&String> = ledger.accounts.keys().collect();
    ids.sort();
    for id in ids {
        let acc = &ledger.accounts[id];
        let peak = acc.history.iter().max().unwrap();
        println!("{} {}: balance {} peak {} moves {}", id, acc.owner, acc.balance, peak, acc.history.len() - 1);
    }
    let total: i64 = ledger.accounts.values().map(|a| a.balance).sum();
    println!("total {} failed {}", total, failed);
}
