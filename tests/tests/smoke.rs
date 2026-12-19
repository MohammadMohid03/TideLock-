//! Smoke tests: every program loads into LiteSVM, is executable, and its
//! Anchor dispatcher rejects an unknown instruction.

use std::path::PathBuf;

use anchor_lang::prelude::Pubkey;
use litesvm::LiteSVM;
use solana_instruction::Instruction;
use solana_keypair::Keypair;
use solana_message::Message;
use solana_signer::Signer;
use solana_transaction::Transaction;

/// Anchor's `InstructionFallbackNotFound` error code.
const FALLBACK_NOT_FOUND: u32 = 101;

fn program_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../target/deploy")
        .join(format!("{name}.so"))
}

fn programs() -> [(&'static str, Pubkey); 3] {
    [
        ("tidelock_vesting", tidelock_vesting::ID),
        ("tidelock_airdrop", tidelock_airdrop::ID),
        ("tidelock_voter", tidelock_voter::ID),
    ]
}

fn load(svm: &mut LiteSVM, name: &str, id: Pubkey) {
    let path = program_path(name);
    svm.add_program_from_file(id, &path).unwrap_or_else(|e| {
        panic!(
            "load {}: {e:?} (run scripts/build-programs.sh)",
            path.display()
        )
    });
}

#[test]
fn programs_load_and_are_executable() {
    let mut svm = LiteSVM::new();
    for (name, id) in programs() {
        load(&mut svm, name, id);
        let account = svm.get_account(&id).expect("program account exists");
        assert!(account.executable, "{name} is not executable");
    }
}

#[test]
fn unknown_instruction_is_rejected() {
    let mut svm = LiteSVM::new();
    let payer = Keypair::new();
    svm.airdrop(&payer.pubkey(), 1_000_000_000)
        .expect("airdrop");

    for (name, id) in programs() {
        load(&mut svm, name, id);
        // Eight bytes that match no instruction discriminator.
        let ix = Instruction::new_with_bytes(id, &[0xff; 8], vec![]);
        let msg = Message::new(&[ix], Some(&payer.pubkey()));
        let tx = Transaction::new(&[&payer], msg, svm.latest_blockhash());
        let err = svm
            .send_transaction(tx)
            .expect_err("unknown instruction must fail");
        let text = format!("{:?}", err.err);
        assert!(
            text.contains(&format!("Custom({FALLBACK_NOT_FOUND})")),
            "{name}: unexpected error {text}"
        );
        svm.expire_blockhash();
    }
}
