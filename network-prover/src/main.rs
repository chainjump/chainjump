//! Test-only release-evidence requester for one fixed Chainjump proof.
//!
//! This host binary plays no role in the Chainjump protocol. The guest,
//! settlement contract, and production solver neither call nor trust it.

use std::{
    collections::HashSet,
    env, fs,
    fs::OpenOptions,
    io::Write as _,
    path::{Path, PathBuf},
    str::FromStr as _,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use alloy_primitives::{Address, Bytes, B256};
use alloy_sol_types::{sol, SolCall as _};
use anyhow::{bail, ensure, Context, Result};
use prost::Message as _;
use serde_json::{json, Value};
use sha2::{Digest as _, Sha256};
use sp1_core_executor::SP1CoreOpts;
use sp1_sdk::{
    network::{
        proto::{
            artifact::{
                artifact_store_client::ArtifactStoreClient, ArtifactType, CreateArtifactRequest,
            },
            auction_network::prover_network_client::ProverNetworkClient,
            auction_types::{
                FulfillmentStrategy, MessageFormat, ProofMode, RequestProofRequest,
                RequestProofRequestBody, TransactionVariant,
            },
            GetProofRequestParamsResponse as ParamsResponse,
        },
        signer::NetworkSigner,
        NetworkClient, NetworkMode,
    },
    Elf, HashableKey as _, NetworkProver, Prover as _, ProverClient, ProvingKey as _, SP1Proof,
    SP1ProofWithPublicValues, SP1PublicValues, SP1Stdin, SP1_CIRCUIT_VERSION,
};
use tonic::transport::{Channel, ClientTlsConfig, Endpoint};

const TOOL_SCOPE_NOTICE: &str = "testing and release-evidence tooling only; this binary plays no role in the Chainjump protocol";
const MAINNET_RPC_URL: &str = "https://rpc.mainnet.succinct.xyz";
const ETHEREUM_MAINNET_CHAIN_ID: u64 = 1;
const GROTH16_GATEWAY: &str = "0x397A5f7f3dBd538f23DE225B51f532c34448dA9B";
const GROTH16_ROUTE_SELECTOR: [u8; 4] = [0x43, 0x88, 0xa2, 0x1c];
const APPROVED_ELF_SHA256: &str =
    "32c40b4af7818afbe7d4be7c95b4814ee86b816bf065179c8eb53c12c08f2ec2";
const APPROVED_PROGRAM_VKEY: &str =
    "0x006945b62356b350b569ca073dd722f3987c09f7aa0210aceb8bf592458d0796";
const APPROVED_NETWORK_VK_HASH: &str =
    "0x34a2db1155acd42d2d3940e75d722f3943e04fbd280842b35717eb24458d0796";
const FIXTURE_WITNESS_HEX: &str = include_str!("../fixtures/witness.hex");
const FIXTURE_PUBLIC_VALUES_HEX: &str = include_str!("../fixtures/public-values.hex");
const TEST_PROVER_WHITELIST: &str = include_str!("../fixtures/prover-whitelist.txt");
const FIXTURE_WITNESS_BYTES: usize = 1_038;
const FIXTURE_WITNESS_SHA256: &str =
    "ef6474dd95cca7e381a8b0bc6c72193dba8fe3c55c7d7337b6cd8effe56093ae";
const FIXTURE_PUBLIC_VALUES_BYTES: usize = 352;
const FIXTURE_PUBLIC_VALUES_SHA256: &str =
    "9b9bdc905f3818a483e56b3289f499afcf000e59d0a2019753ea30ccd97d333d";
const EXPECTED_CYCLES: u64 = 6_504_527_758;
const EXPECTED_PGU: u64 = 7_877_040_142;
const CYCLE_LIMIT: u64 = 8_000_000_000;
const PGU_LIMIT: u64 = 10_000_000_000;
const REQUEST_TIMEOUT_SECONDS: u64 = 3_600;
const AUCTION_TIMEOUT_SECONDS: u64 = 600;
const MINIMUM_AUCTION_PERIOD_SECONDS: u64 = 15;
// The market endpoint timestamps the underlying input, which currently advances
// on a coarser cadence than the request-parameter RPC. The signed RPC price and
// mandatory total-cost cap remain the immediate spend controls.
const MAXIMUM_MARKET_PRICE_AGE_SECONDS: u64 = 3_600;
const PROVE_WEI: u128 = 1_000_000_000_000_000_000;
const PENDING_REQUEST_MARKER: &str = "pending\n";
const MAXIMUM_SIGNED_REQUEST_BYTES: usize = 8 * 1024;
const MAXIMUM_ARTIFACT_URI_BYTES: usize = 4 * 1024;
const NETWORK_SIGNATURE_BYTES: usize = 65;

const USAGE: &str = "usage:
  chainjump-network-prover validate <elf> <vkey-file>
  chainjump-network-prover execute <elf> <vkey-file>
  chainjump-network-prover account <private-key-file>
  chainjump-network-prover prove <private-key-file> <elf> <vkey-file> <request-id-file> <proof-file> <evm-proof-file> <maximum-PROVE-cost>
  chainjump-network-prover resume <private-key-file> <elf> <vkey-file> <request-id-file> <proof-file> <evm-proof-file>
  chainjump-network-prover adopt-request <request-id-file> <request-id>
  EVM_RPC_URL=<url> chainjump-network-prover evm-verify <elf> <vkey-file> <proof-file>";

sol! {
    interface ISP1Verifier {
        function verifyProof(
            bytes32 programVKey,
            bytes calldata publicValues,
            bytes calldata proofBytes
        ) external view;
    }
}

struct ReleaseInputs {
    elf: Vec<u8>,
    witness: Vec<u8>,
    expected_public_values: Vec<u8>,
    expected_vkey: [u8; 32],
    expected_network_vk_hash: [u8; 32],
}

struct Quote {
    balance_wei: u128,
    market_price: u128,
    market_as_of: u64,
    base_fee: u64,
    raw_price: u64,
    tick_size: u64,
    price_cap: u64,
    cost_cap: u128,
    auctioneer: Address,
    executor: Address,
    verifier: Address,
    treasury: Address,
    domain: Vec<u8>,
}

struct SignedProofRequest(RequestProofRequest);

impl SignedProofRequest {
    fn encode(&self) -> Vec<u8> {
        self.0.encode_to_vec()
    }

    fn decode(encoded: &[u8]) -> Result<Self> {
        ensure!(
            !encoded.is_empty() && encoded.len() <= MAXIMUM_SIGNED_REQUEST_BYTES,
            "signed request is empty or exceeds {MAXIMUM_SIGNED_REQUEST_BYTES} bytes"
        );
        RequestProofRequest::decode(encoded)
            .map(Self)
            .context("decoding durable signed proof request")
    }

    fn body(&self) -> Result<&RequestProofRequestBody> {
        self.0
            .body
            .as_ref()
            .context("signed proof request omitted its body")
    }
}

struct OneShotProofClient {
    signer: NetworkSigner,
    network: ProverNetworkClient<Channel>,
    artifacts: ArtifactStoreClient<Channel>,
    http: reqwest::Client,
}

impl OneShotProofClient {
    fn new(signer: NetworkSigner) -> Result<Self> {
        let endpoint = Endpoint::new(MAINNET_RPC_URL.to_owned())?
            .timeout(Duration::from_secs(60))
            .connect_timeout(Duration::from_secs(15))
            .tcp_keepalive(Some(Duration::from_secs(60)))
            .tcp_nodelay(true)
            .tls_config(ClientTlsConfig::new().with_enabled_roots())?;
        let channel = endpoint.connect_lazy();
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(60))
            .build()
            .context("building stdin artifact upload client")?;
        Ok(Self {
            signer,
            network: ProverNetworkClient::new(channel.clone()),
            artifacts: ArtifactStoreClient::new(channel),
            http,
        })
    }

    async fn upload_stdin(&mut self, stdin: &SP1Stdin) -> Result<String> {
        let signature = self.signer.sign_message(b"create_artifact").await?;
        let mut signature = signature.as_bytes().to_vec();
        let recovery_id = signature
            .last_mut()
            .context("SP1 artifact signature is empty")?;
        *recovery_id = recovery_id
            .checked_add(27)
            .context("SP1 artifact recovery ID overflow")?;
        let response = self
            .artifacts
            .create_artifact(CreateArtifactRequest {
                signature,
                artifact_type: ArtifactType::Stdin.into(),
            })
            .await
            .context("creating public SP1 stdin artifact")?
            .into_inner();
        ensure_bounded_artifact_uri(&response.artifact_uri, "stdin artifact URI")?;
        ensure_bounded_artifact_uri(
            &response.artifact_presigned_url,
            "stdin artifact upload URL",
        )?;
        let artifact_uri = response.artifact_uri;

        let serialized = bincode::serialize(stdin).context("serializing SP1 stdin")?;
        let compressed =
            zstd::encode_all(serialized.as_slice(), 3).context("compressing SP1 stdin")?;
        let response = self
            .http
            .put(&response.artifact_presigned_url)
            .body(compressed)
            .send()
            .await
            .context("uploading public SP1 stdin artifact")?;
        ensure!(
            response.status().is_success(),
            "SP1 stdin artifact upload failed with HTTP {}",
            response.status()
        );
        Ok(artifact_uri)
    }

    #[allow(clippy::too_many_arguments)]
    async fn sign_request(
        &self,
        nonce: u64,
        stdin_uri: &str,
        deadline: u64,
        release: &ReleaseInputs,
        quote: &Quote,
        whitelist: &[Address],
    ) -> Result<SignedProofRequest> {
        let public_values_hash =
            SP1PublicValues::from(release.expected_public_values.as_slice()).hash();
        let body = RequestProofRequestBody {
            nonce,
            version: format!("sp1-{SP1_CIRCUIT_VERSION}"),
            vk_hash: release.expected_network_vk_hash.to_vec(),
            mode: ProofMode::Groth16.into(),
            strategy: FulfillmentStrategy::Auction.into(),
            stdin_uri: stdin_uri.to_owned(),
            deadline,
            cycle_limit: CYCLE_LIMIT,
            gas_limit: PGU_LIMIT,
            min_auction_period: MINIMUM_AUCTION_PERIOD_SECONDS,
            whitelist: whitelist.iter().map(|address| address.to_vec()).collect(),
            domain: quote.domain.clone(),
            auctioneer: quote.auctioneer.to_vec(),
            executor: quote.executor.to_vec(),
            verifier: quote.verifier.to_vec(),
            treasury: quote.treasury.to_vec(),
            public_values_hash: Some(public_values_hash.to_vec()),
            base_fee: quote.base_fee.to_string(),
            max_price_per_pgu: quote.price_cap.to_string(),
            variant: TransactionVariant::RequestVariant.into(),
            stdin_private: false,
        };
        let signature = self
            .signer
            .sign_message(&body.encode_to_vec())
            .await?
            .as_bytes()
            .to_vec();
        let signed = SignedProofRequest(RequestProofRequest {
            format: MessageFormat::Binary.into(),
            signature,
            body: Some(body),
        });
        validate_signed_request(&signed, release, whitelist)?;
        Ok(signed)
    }

    async fn send_once(&mut self, signed: SignedProofRequest) -> Result<B256> {
        let response = self
            .network
            .request_proof(signed.0)
            .await
            .context("sending exact nonce-bound proof request once")?
            .into_inner();
        let request_id = response
            .body
            .context("SP1 proof response omitted its body")?
            .request_id;
        ensure!(
            request_id.len() == B256::len_bytes(),
            "SP1 proof response omitted a 32-byte request ID"
        );
        Ok(B256::from_slice(&request_id))
    }
}

#[tokio::main]
async fn main() -> Result<()> {
    eprintln!("chainjump-network-prover: {TOOL_SCOPE_NOTICE}");
    install_crypto_provider();

    let mut args = env::args().skip(1);
    let command = args.next().context(USAGE)?;
    match command.as_str() {
        "validate" => {
            let elf = args.next().context(USAGE)?;
            let vkey = args.next().context(USAGE)?;
            ensure_no_more_args(args)?;
            validate_release(Path::new(&elf), Path::new(&vkey))
        }
        "execute" => {
            let elf = args.next().context(USAGE)?;
            let vkey = args.next().context(USAGE)?;
            ensure_no_more_args(args)?;
            execute_release(Path::new(&elf), Path::new(&vkey)).await
        }
        "account" => {
            let key = args.next().context(USAGE)?;
            ensure_no_more_args(args)?;
            print_account(Path::new(&key)).await
        }
        "prove" => {
            let key = args.next().context(USAGE)?;
            let elf = args.next().context(USAGE)?;
            let vkey = args.next().context(USAGE)?;
            let request_id = args.next().context(USAGE)?;
            let proof = args.next().context(USAGE)?;
            let evm_proof = args.next().context(USAGE)?;
            let maximum_cost = args.next().context(USAGE)?;
            ensure_no_more_args(args)?;
            prove_or_resume(
                true,
                Path::new(&key),
                Path::new(&elf),
                Path::new(&vkey),
                Path::new(&request_id),
                Path::new(&proof),
                Path::new(&evm_proof),
                Some(parse_prove(&maximum_cost)?),
            )
            .await
        }
        "resume" => {
            let key = args.next().context(USAGE)?;
            let elf = args.next().context(USAGE)?;
            let vkey = args.next().context(USAGE)?;
            let request_id = args.next().context(USAGE)?;
            let proof = args.next().context(USAGE)?;
            let evm_proof = args.next().context(USAGE)?;
            ensure_no_more_args(args)?;
            prove_or_resume(
                false,
                Path::new(&key),
                Path::new(&elf),
                Path::new(&vkey),
                Path::new(&request_id),
                Path::new(&proof),
                Path::new(&evm_proof),
                None,
            )
            .await
        }
        "adopt-request" => {
            let request_id_path = args.next().context(USAGE)?;
            let request_id = args.next().context(USAGE)?;
            ensure_no_more_args(args)?;
            adopt_request(Path::new(&request_id_path), &request_id)
        }
        "evm-verify" => {
            let elf = args.next().context(USAGE)?;
            let vkey = args.next().context(USAGE)?;
            let proof = args.next().context(USAGE)?;
            ensure_no_more_args(args)?;
            evm_verify(Path::new(&elf), Path::new(&vkey), Path::new(&proof)).await
        }
        _ => bail!(USAGE),
    }
}

fn install_crypto_provider() {
    let _ = rustls::crypto::ring::default_provider().install_default();
}

fn ensure_no_more_args(mut args: impl Iterator<Item = String>) -> Result<()> {
    ensure!(args.next().is_none(), "{USAGE}");
    Ok(())
}

fn validate_release(elf_path: &Path, vkey_path: &Path) -> Result<()> {
    let release = load_release(elf_path, vkey_path)?;
    println!("release ELF: {} bytes", release.elf.len());
    println!("ELF SHA-256: {APPROVED_ELF_SHA256}");
    println!("program vkey: {APPROVED_PROGRAM_VKEY}");
    println!("network program hash: {APPROVED_NETWORK_VK_HASH}");
    println!("fixture witness: {} bytes", release.witness.len());
    println!(
        "fixture public values: {} bytes",
        release.expected_public_values.len()
    );
    println!("network access: no");
    println!("proof request submitted: no");
    println!("tool scope: {TOOL_SCOPE_NOTICE}");
    Ok(())
}

async fn execute_release(elf_path: &Path, vkey_path: &Path) -> Result<()> {
    let release = load_release(elf_path, vkey_path)?;
    let prover = metered_local_executor().await;
    execute_release_locally(&prover, &release).await?;
    println!("network access: no");
    println!("proof request submitted: no");
    println!("tool scope: {TOOL_SCOPE_NOTICE}");
    Ok(())
}

async fn print_account(key_path: &Path) -> Result<()> {
    let signer = read_signer(key_path)?;
    let address = signer.address();
    let client = NetworkClient::new(signer, MAINNET_RPC_URL, NetworkMode::Mainnet);
    println!("requester address: {address}");
    let balance = client
        .get_balance()
        .await
        .context("querying requester balance")?;
    println!(
        "balance (PROVE): {}",
        format_prove(balance.to_string().parse()?)
    );
    let quote = query_quote(&client).await?;
    print_quote(&quote);
    ensure_market_quote_fresh(&quote)?;
    println!("program registration attempted: no");
    println!("proof request submitted: no");
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn prove_or_resume(
    submit: bool,
    key_path: &Path,
    elf_path: &Path,
    vkey_path: &Path,
    request_id_path: &Path,
    proof_path: &Path,
    evm_proof_path: &Path,
    maximum_operator_cost: Option<u128>,
) -> Result<()> {
    let release = load_release(elf_path, vkey_path)?;
    let signed_request_path = signed_request_path(request_id_path);
    if submit {
        refuse_existing_submission_outputs(
            request_id_path,
            &signed_request_path,
            proof_path,
            evm_proof_path,
        )?;
        let local_executor = metered_local_executor().await;
        execute_release_locally(&local_executor, &release).await?;
    }

    let signer = read_signer(key_path)?;
    let requester = signer.address();
    let network_client = NetworkClient::new(signer.clone(), MAINNET_RPC_URL, NetworkMode::Mainnet);
    let mut one_shot = OneShotProofClient::new(signer.clone())?;
    let prover = NetworkProver::new(signer, MAINNET_RPC_URL, NetworkMode::Mainnet).await;
    let proving_key = prover
        .setup(Elf::from(release.elf.clone()))
        .await
        .context("setting up the reviewed Chainjump program")?;
    let derived_vkey = decode_32(
        &proving_key.verifying_key().bytes32(),
        "derived program vkey",
    )?;
    ensure!(
        derived_vkey == release.expected_vkey,
        "derived program vkey does not match the reviewed release"
    );
    let derived_network_vk_hash = NetworkClient::get_vk_hash(proving_key.verifying_key())
        .context("deriving the Succinct Network program hash")?;
    ensure!(
        derived_network_vk_hash.as_slice() == release.expected_network_vk_hash,
        "derived Succinct Network program hash does not match the reviewed release"
    );
    let registered = prover
        .register_program(proving_key.verifying_key(), proving_key.elf())
        .await
        .context("idempotently registering the reviewed Chainjump program")?;
    ensure!(
        registered == derived_network_vk_hash,
        "Succinct registered an unexpected network program hash: expected {derived_network_vk_hash:#x}, got {registered:#x}"
    );

    let request_id = if submit {
        let stdin_uri = one_shot
            .upload_stdin(&build_stdin(&release.witness))
            .await?;
        let quote = query_quote(&network_client).await?;
        ensure_market_quote_fresh(&quote)?;
        let maximum_operator_cost = maximum_operator_cost.context("missing operator cost cap")?;
        ensure!(
            quote.cost_cap <= maximum_operator_cost,
            "current worst-case request cost {} PROVE exceeds the operator cap {} PROVE",
            format_prove(quote.cost_cap),
            format_prove(maximum_operator_cost)
        );
        ensure!(
            quote.balance_wei >= quote.cost_cap,
            "requester balance {} PROVE is below the worst-case request cost {} PROVE",
            format_prove(quote.balance_wei),
            format_prove(quote.cost_cap)
        );
        print_quote(&quote);

        let whitelist = test_prover_whitelist()?;
        let nonce = network_client
            .get_nonce()
            .await
            .context("querying requester nonce")?;
        let deadline = unix_time()?
            .checked_add(REQUEST_TIMEOUT_SECONDS)
            .context("proof request deadline overflow")?;
        let signed = one_shot
            .sign_request(nonce, &stdin_uri, deadline, &release, &quote, &whitelist)
            .await
            .context("signing one nonce-bound proof request")?;
        write_signed_request(&signed_request_path, &signed)?;
        prepare_request_journal(request_id_path)?;
        let request_id = one_shot
            .send_once(signed)
            .await
            .context(
                "proof submission response is ambiguous; resume can replay only the identical signed nonce-bound request, or adopt an exact request ID recovered from requester history",
            )?;
        replace_request_journal(request_id_path, request_id)?;
        println!("request ID: {request_id:#x}");
        request_id
    } else {
        recover_or_read_request_id(
            &network_client,
            &mut one_shot,
            request_id_path,
            &signed_request_path,
            &release,
        )
        .await?
    };

    let proof = prover
        .wait_proof(
            request_id,
            Some(Duration::from_secs(REQUEST_TIMEOUT_SECONDS)),
            Some(Duration::from_secs(AUCTION_TIMEOUT_SECONDS)),
        )
        .await
        .context("waiting for the fixed Chainjump Groth16 proof")?;
    verify_and_save(
        &prover,
        &proving_key,
        &proof,
        &release.expected_public_values,
        proof_path,
        evm_proof_path,
    )?;
    validate_request_record(&prover, request_id, requester, &release).await?;
    println!("request ID: {request_id:#x}");
    println!("SDK proof path: {}", proof_path.display());
    println!("EVM proof path: {}", evm_proof_path.display());
    println!("SP1 local verification: passed");
    Ok(())
}

async fn metered_local_executor() -> sp1_sdk::LightProver {
    // Gas metering uses ~2.2 GiB per trace slot. One slot retains
    // the canonical chunk size (and therefore the canonical PGU calculation)
    // while avoiding the default two-slot ~4.4 GiB shared-memory requirement.
    let options = SP1CoreOpts {
        gas_trace_chunk_slots: 1,
        ..SP1CoreOpts::default()
    };
    ProverClient::builder()
        .light()
        .core_opts(options)
        .build()
        .await
}

async fn execute_release_locally<P: sp1_sdk::Prover>(
    prover: &P,
    release: &ReleaseInputs,
) -> Result<()> {
    println!("local execution: starting complete fixed Chainjump guest");
    let (public_values, report) = prover
        .execute(
            Elf::from(release.elf.clone()),
            build_stdin(&release.witness),
        )
        .cycle_limit(CYCLE_LIMIT)
        .calculate_gas(true)
        .await
        .context("executing the reviewed Chainjump program locally")?;
    ensure!(
        public_values.as_slice() == release.expected_public_values,
        "local execution emitted a journal different from the fixed release fixture"
    );
    let cycles = report.total_instruction_count();
    ensure!(
        cycles == EXPECTED_CYCLES,
        "local execution used {cycles} cycles instead of the reviewed {EXPECTED_CYCLES}"
    );
    let pgu = report
        .gas()
        .context("metered local execution omitted its PGU measurement")?;
    ensure!(
        pgu == EXPECTED_PGU,
        "metered local execution used {pgu} PGU instead of the reviewed {EXPECTED_PGU}"
    );
    ensure!(
        EXPECTED_PGU <= PGU_LIMIT,
        "reviewed local execution PGU exceeds the signed request limit"
    );
    println!("local execution: passed ({cycles} cycles; {pgu} PGU)");
    Ok(())
}

fn build_stdin(witness: &[u8]) -> SP1Stdin {
    let mut stdin = SP1Stdin::new();
    stdin.write_vec(witness.to_vec());
    stdin
}

async fn validate_request_record(
    prover: &NetworkProver,
    request_id: B256,
    requester: Address,
    release: &ReleaseInputs,
) -> Result<()> {
    let request = prover
        .get_proof_request(request_id)
        .await
        .context("querying fulfilled request details")?
        .context("fulfilled request details are not visible")?;
    ensure!(
        request.request_id == request_id.as_slice(),
        "request details returned the wrong ID"
    );
    ensure!(
        request.requester == requester.as_slice(),
        "request details returned the wrong requester"
    );
    ensure!(
        request.vk_hash == release.expected_network_vk_hash,
        "request details returned the wrong network program hash"
    );
    ensure!(
        request.version == format!("sp1-{SP1_CIRCUIT_VERSION}"),
        "request details returned the wrong SP1 version"
    );
    ensure!(
        request.mode == ProofMode::Groth16 as i32,
        "request details returned a non-Groth16 proof mode"
    );
    ensure!(
        request.strategy == FulfillmentStrategy::Auction as i32,
        "request details returned a non-auction strategy"
    );
    ensure!(
        request.cycle_limit == CYCLE_LIMIT,
        "request details returned the wrong cycle limit"
    );
    ensure!(
        request.gas_limit == PGU_LIMIT,
        "request details returned the wrong PGU limit"
    );
    ensure!(
        request.cycles == Some(EXPECTED_CYCLES),
        "network execution cycle measurement does not match the reviewed local execution"
    );
    let gas_used = request
        .gas_used
        .context("fulfilled request omitted measured PGU")?;
    ensure!(
        gas_used <= PGU_LIMIT,
        "measured PGU exceeds the signed request limit"
    );
    ensure!(
        !request.stdin_private,
        "fixed public test fixture was unexpectedly submitted as private stdin"
    );
    println!("network execution cycles: {}", request.cycles.unwrap());
    println!("network measured PGU: {gas_used}");
    if let Some(deduction) = request.deduction_amount.as_deref() {
        println!("request deduction (PROVE wei): {deduction}");
    }
    if let Some(refund) = request.refund_amount.as_deref() {
        println!("request refund (PROVE wei): {refund}");
    }
    Ok(())
}

fn load_release(elf_path: &Path, vkey_path: &Path) -> Result<ReleaseInputs> {
    let elf = fs::read(elf_path)
        .with_context(|| format!("reading SP1 ELF from {}", elf_path.display()))?;
    validate_elf(&elf)?;
    let expected_vkey = validate_vkey_file(vkey_path)?;
    let expected_network_vk_hash =
        decode_32(APPROVED_NETWORK_VK_HASH, "approved network program hash")?;
    let witness = decode_fixture(
        FIXTURE_WITNESS_HEX,
        FIXTURE_WITNESS_BYTES,
        FIXTURE_WITNESS_SHA256,
        "difficulty-one witness",
    )?;
    let expected_public_values = decode_fixture(
        FIXTURE_PUBLIC_VALUES_HEX,
        FIXTURE_PUBLIC_VALUES_BYTES,
        FIXTURE_PUBLIC_VALUES_SHA256,
        "expected public values",
    )?;
    Ok(ReleaseInputs {
        elf,
        witness,
        expected_public_values,
        expected_vkey,
        expected_network_vk_hash,
    })
}

fn validate_elf(elf: &[u8]) -> Result<()> {
    let actual = hex::encode(Sha256::digest(elf));
    ensure!(
        actual == APPROVED_ELF_SHA256,
        "ELF SHA-256 mismatch: expected {APPROVED_ELF_SHA256}, got {actual}"
    );
    Ok(())
}

fn validate_vkey_file(path: &Path) -> Result<[u8; 32]> {
    let value = fs::read_to_string(path)
        .with_context(|| format!("reading program vkey from {}", path.display()))?;
    let actual = decode_32(value.trim(), "program vkey")?;
    let expected = decode_32(APPROVED_PROGRAM_VKEY, "approved program vkey")?;
    ensure!(
        actual == expected,
        "program vkey file does not match the reviewed release"
    );
    Ok(actual)
}

fn decode_fixture(
    value: &str,
    expected_len: usize,
    expected_sha: &str,
    name: &str,
) -> Result<Vec<u8>> {
    let bytes = hex::decode(value.trim()).with_context(|| format!("decoding {name}"))?;
    ensure!(
        bytes.len() == expected_len,
        "{name} must be {expected_len} bytes, got {}",
        bytes.len()
    );
    let actual_sha = hex::encode(Sha256::digest(&bytes));
    ensure!(
        actual_sha == expected_sha,
        "{name} SHA-256 mismatch: expected {expected_sha}, got {actual_sha}"
    );
    Ok(bytes)
}

fn test_prover_whitelist() -> Result<Vec<Address>> {
    let whitelist = TEST_PROVER_WHITELIST
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| Address::from_str(line).with_context(|| format!("parsing prover {line}")))
        .collect::<Result<Vec<_>>>()?;
    ensure!(
        !whitelist.is_empty()
            && whitelist.iter().all(|address| !address.is_zero())
            && whitelist.iter().collect::<HashSet<_>>().len() == whitelist.len(),
        "test prover whitelist must be nonempty, nonzero, and duplicate-free"
    );
    Ok(whitelist)
}

fn ensure_bounded_artifact_uri(value: &str, name: &str) -> Result<()> {
    ensure!(
        !value.is_empty() && value.len() <= MAXIMUM_ARTIFACT_URI_BYTES && value.is_ascii(),
        "{name} is empty or exceeds its fixed size or character limit"
    );
    Ok(())
}

fn validate_signed_request(
    signed: &SignedProofRequest,
    release: &ReleaseInputs,
    whitelist: &[Address],
) -> Result<()> {
    let body = signed.body()?;
    let expected_public_values_hash =
        SP1PublicValues::from(release.expected_public_values.as_slice()).hash();
    let expected_whitelist = whitelist
        .iter()
        .map(|address| address.to_vec())
        .collect::<Vec<_>>();
    ensure_bounded_artifact_uri(&body.stdin_uri, "stdin artifact URI")?;
    ensure!(
        signed.0.format == MessageFormat::Binary as i32
            && signed.0.signature.len() == NETWORK_SIGNATURE_BYTES
            && body.version == format!("sp1-{SP1_CIRCUIT_VERSION}")
            && body.vk_hash.as_slice() == release.expected_network_vk_hash
            && body.mode == ProofMode::Groth16 as i32
            && body.strategy == FulfillmentStrategy::Auction as i32
            && body.deadline != 0
            && body.cycle_limit == CYCLE_LIMIT
            && body.gas_limit == PGU_LIMIT
            && body.min_auction_period == MINIMUM_AUCTION_PERIOD_SECONDS
            && body.whitelist == expected_whitelist
            && body.domain.len() == 32
            && body.auctioneer.len() == Address::len_bytes()
            && body.executor.len() == Address::len_bytes()
            && body.verifier.len() == Address::len_bytes()
            && body.treasury.len() == Address::len_bytes()
            && body.public_values_hash.as_deref() == Some(expected_public_values_hash.as_slice())
            && body.variant == TransactionVariant::RequestVariant as i32
            && !body.stdin_private,
        "durable signed proof request differs from the fixed test request"
    );
    for (bytes, name) in [
        (body.auctioneer.as_slice(), "auctioneer"),
        (body.executor.as_slice(), "executor"),
        (body.verifier.as_slice(), "verifier"),
        (body.treasury.as_slice(), "treasury"),
    ] {
        parse_network_address(bytes, name)?;
    }
    parse_u64(&body.base_fee, "signed Groth16 base fee")?;
    ensure!(
        parse_u64(&body.max_price_per_pgu, "signed maximum price per PGU")? != 0,
        "signed maximum price per PGU is zero"
    );
    ensure!(
        signed.0.encoded_len() <= MAXIMUM_SIGNED_REQUEST_BYTES,
        "signed proof request exceeds {MAXIMUM_SIGNED_REQUEST_BYTES} bytes"
    );
    Ok(())
}

fn signed_request_path(request_id_path: &Path) -> PathBuf {
    let mut path = request_id_path.as_os_str().to_os_string();
    path.push(".signed-request.bin");
    PathBuf::from(path)
}

fn refuse_existing_submission_outputs(
    request_id_path: &Path,
    signed_request_path: &Path,
    proof_path: &Path,
    evm_proof_path: &Path,
) -> Result<()> {
    for (path, description) in [
        (request_id_path, "request journal"),
        (signed_request_path, "signed request journal"),
        (proof_path, "SDK proof"),
        (evm_proof_path, "EVM proof"),
    ] {
        ensure!(
            !path.exists(),
            "refusing a new paid request because the {description} already exists: {}; use resume or a separately reviewed output directory",
            path.display()
        );
    }
    Ok(())
}

fn write_signed_request(path: &Path, signed: &SignedProofRequest) -> Result<()> {
    let encoded = signed.encode();
    ensure!(
        !encoded.is_empty() && encoded.len() <= MAXIMUM_SIGNED_REQUEST_BYTES,
        "signed proof request is empty or too large"
    );
    ensure_parent(path)?;
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let mut file = options
        .open(path)
        .with_context(|| format!("creating signed request journal {}", path.display()))?;
    file.write_all(&encoded)?;
    file.sync_all()?;
    sync_parent(path)
}

fn read_signed_request(path: &Path) -> Result<SignedProofRequest> {
    let metadata = fs::symlink_metadata(path)
        .with_context(|| format!("reading signed request metadata from {}", path.display()))?;
    ensure!(
        metadata.file_type().is_file(),
        "signed request journal must be a regular, nonsymlink file: {}",
        path.display()
    );
    ensure!(
        metadata.len() <= MAXIMUM_SIGNED_REQUEST_BYTES as u64,
        "signed request journal is too large"
    );
    let encoded = fs::read(path)
        .with_context(|| format!("reading signed request journal {}", path.display()))?;
    SignedProofRequest::decode(&encoded)
}

async fn recover_or_read_request_id(
    network_client: &NetworkClient,
    one_shot: &mut OneShotProofClient,
    request_id_path: &Path,
    signed_request_path: &Path,
    release: &ReleaseInputs,
) -> Result<B256> {
    if request_id_path.exists() {
        let value = fs::read_to_string(request_id_path)
            .with_context(|| format!("reading request journal {}", request_id_path.display()))?;
        if value != PENDING_REQUEST_MARKER {
            return B256::from_str(value.trim()).context("parsing recorded request ID");
        }
    }

    let signed = read_signed_request(signed_request_path)?;
    let whitelist = test_prover_whitelist()?;
    validate_signed_request(&signed, release, &whitelist)?;
    let body = signed.body()?;
    let nonce = body.nonce;
    let deadline = body.deadline;
    let current_nonce = network_client
        .get_nonce()
        .await
        .context("querying requester nonce during recovery")?;
    if current_nonce > nonce {
        bail!(
            "requester nonce advanced from the signed {nonce} to {current_nonce}; do not submit another request: inspect requester history and adopt the exact request ID"
        );
    }
    ensure!(
        current_nonce == nonce,
        "requester nonce moved backwards from the signed {nonce} to {current_nonce}; refusing recovery"
    );
    ensure!(
        unix_time()? < deadline,
        "the exact signed request expired at {deadline}; it cannot be replayed and no new paid request was authorized"
    );
    if !request_id_path.exists() {
        prepare_request_journal(request_id_path)?;
    }
    let request_id = one_shot.send_once(signed).await.context(
        "exact signed-request replay was ambiguous; no fresh nonce or authorization was created",
    )?;
    replace_request_journal(request_id_path, request_id)?;
    println!("request ID recovered by identical signed-byte replay: {request_id:#x}");
    Ok(request_id)
}

fn prepare_request_journal(path: &Path) -> Result<()> {
    ensure_parent(path)?;
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let mut file = options
        .open(path)
        .with_context(|| format!("creating pending request journal {}", path.display()))?;
    file.write_all(PENDING_REQUEST_MARKER.as_bytes())?;
    file.sync_all()?;
    sync_parent(path)?;
    Ok(())
}

fn replace_request_journal(path: &Path, request_id: B256) -> Result<()> {
    let existing = fs::read_to_string(path)
        .with_context(|| format!("reading request journal {}", path.display()))?;
    ensure!(
        existing == PENDING_REQUEST_MARKER,
        "request journal is not in the pending state"
    );
    let temporary = temporary_path(path);
    ensure!(
        !temporary.exists(),
        "request journal temporary file already exists: {}",
        temporary.display()
    );
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let mut file = options.open(&temporary).with_context(|| {
        format!(
            "creating request journal temporary file {}",
            temporary.display()
        )
    })?;
    writeln!(file, "{request_id:#x}")?;
    file.sync_all()?;
    fs::rename(&temporary, path)
        .with_context(|| format!("installing request ID in {}", path.display()))?;
    sync_parent(path)?;
    Ok(())
}

#[cfg(test)]
fn read_request_id(path: &Path) -> Result<B256> {
    let value = fs::read_to_string(path)
        .with_context(|| format!("reading request journal {}", path.display()))?;
    ensure!(
        value != PENDING_REQUEST_MARKER,
        "request response is unresolved; inspect requester history and use adopt-request with the exact recovered request ID"
    );
    B256::from_str(value.trim()).context("parsing recorded request ID")
}

fn adopt_request(path: &Path, request_id: &str) -> Result<()> {
    let request_id = B256::from_str(request_id).context("parsing adopted request ID")?;
    replace_request_journal(path, request_id)?;
    println!("request ID adopted: {request_id:#x}");
    println!("new proof request submitted: no");
    Ok(())
}

fn temporary_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(".partial");
    PathBuf::from(name)
}

fn ensure_parent(path: &Path) -> Result<()> {
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent)
            .with_context(|| format!("creating output directory {}", parent.display()))?;
    }
    Ok(())
}

fn sync_parent(path: &Path) -> Result<()> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::File::open(parent)
        .with_context(|| format!("opening output directory {}", parent.display()))?
        .sync_all()
        .with_context(|| format!("synchronizing output directory {}", parent.display()))
}

fn read_signer(path: &Path) -> Result<NetworkSigner> {
    let metadata = fs::symlink_metadata(path)
        .with_context(|| format!("reading private-key metadata from {}", path.display()))?;
    ensure!(
        metadata.file_type().is_file(),
        "private-key path must be a regular, nonsymlink file: {}",
        path.display()
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        ensure!(
            metadata.permissions().mode() & 0o077 == 0,
            "private-key file must not be accessible by group or others: {}",
            path.display()
        );
    }
    ensure!(
        metadata.len() <= 256,
        "private-key file is unexpectedly large"
    );
    let private_key = fs::read_to_string(path)
        .with_context(|| format!("reading requester private key from {}", path.display()))?;
    let trimmed = private_key.trim();
    ensure!(
        !trimmed.is_empty() && !trimmed.chars().any(char::is_whitespace),
        "private-key file must contain exactly one token"
    );
    NetworkSigner::local(trimmed).context("parsing requester private key")
}

async fn query_quote(client: &NetworkClient) -> Result<Quote> {
    let balance = client
        .get_balance()
        .await
        .context("querying requester balance")?;
    let balance_wei = balance
        .to_string()
        .parse::<u128>()
        .context("requester balance does not fit u128")?;
    let market = client
        .get_market_price_per_pgu()
        .await
        .context("querying current PGU market price")?;
    let now = unix_time()?;
    ensure!(
        market.as_of <= now.saturating_add(30),
        "SP1 market quote timestamp is implausibly far in the future"
    );
    let params = client
        .get_proof_request_params(sp1_sdk::SP1ProofMode::Groth16.into())
        .await
        .context("querying Groth16 request parameters")?;
    let ParamsResponse::Auction(params) = params else {
        bail!("SP1 mainnet did not return auction request parameters");
    };
    ensure!(
        params.tick_size != 0,
        "SP1 network returned a zero price tick"
    );
    ensure!(
        params.domain.len() == 32,
        "SP1 request domain is not 32 bytes"
    );
    let raw_price = parse_u64(&params.max_price_per_pgu, "RPC max price per PGU")?;
    let buffered = raw_price
        .checked_mul(120)
        .context("buffered proof price overflow")?
        / 100;
    let price_cap = align_down_to_tick(buffered, params.tick_size);
    ensure!(
        price_cap >= raw_price && price_cap != 0,
        "buffered proof price cap is below the current RPC quote"
    );
    let network_floor = if params.network_floor_price_per_pgu.is_empty() {
        0
    } else {
        parse_u64(
            &params.network_floor_price_per_pgu,
            "RPC minimum price per PGU",
        )?
    };
    ensure!(
        price_cap >= network_floor,
        "quoted proof price cap is below the network minimum"
    );
    let base_fee = parse_u64(&params.base_fee, "Groth16 base fee")?;
    let cost_cap = u128::from(price_cap)
        .checked_mul(u128::from(PGU_LIMIT))
        .and_then(|pgu| pgu.checked_add(u128::from(base_fee)))
        .context("proof request cost cap overflow")?;
    Ok(Quote {
        balance_wei,
        market_price: market.wei,
        market_as_of: market.as_of,
        base_fee,
        raw_price,
        tick_size: params.tick_size,
        price_cap,
        cost_cap,
        auctioneer: parse_network_address(&params.auctioneer, "auctioneer")?,
        executor: parse_network_address(&params.executor, "executor")?,
        verifier: parse_network_address(&params.verifier, "verifier")?,
        treasury: parse_network_address(&params.treasury, "treasury")?,
        domain: params.domain,
    })
}

fn ensure_market_quote_fresh(quote: &Quote) -> Result<()> {
    let now = unix_time()?;
    let market_age = now.saturating_sub(quote.market_as_of);
    ensure!(
        market_age <= MAXIMUM_MARKET_PRICE_AGE_SECONDS,
        "SP1 market quote is stale: as-of {as_of}, now {now}, age {market_age}s, maximum {MAXIMUM_MARKET_PRICE_AGE_SECONDS}s",
        as_of = quote.market_as_of,
    );
    Ok(())
}

fn print_quote(quote: &Quote) {
    println!("balance (PROVE): {}", format_prove(quote.balance_wei));
    println!("market price (PROVE wei/PGU): {}", quote.market_price);
    println!("market price timestamp: {}", quote.market_as_of);
    println!("Groth16 base fee (PROVE wei): {}", quote.base_fee);
    println!("RPC max price (PROVE wei/PGU): {}", quote.raw_price);
    println!("auction tick (PROVE wei/PGU): {}", quote.tick_size);
    println!("signed price cap (PROVE wei/PGU): {}", quote.price_cap);
    println!("cycle limit: {CYCLE_LIMIT}");
    println!("PGU limit: {PGU_LIMIT}");
    println!(
        "worst-case request cost (PROVE): {}",
        format_prove(quote.cost_cap)
    );
}

fn parse_network_address(value: &[u8], name: &str) -> Result<Address> {
    ensure!(
        value.len() == Address::len_bytes(),
        "SP1 {name} address is not 20 bytes"
    );
    let address = Address::from_slice(value);
    ensure!(!address.is_zero(), "SP1 {name} address is zero");
    Ok(address)
}

fn parse_u64(value: &str, name: &str) -> Result<u64> {
    value
        .parse()
        .with_context(|| format!("parsing {name}: {value}"))
}

fn align_down_to_tick(value: u64, tick: u64) -> u64 {
    value - value % tick
}

fn parse_prove(value: &str) -> Result<u128> {
    let (whole, fractional) = value.split_once('.').unwrap_or((value, ""));
    ensure!(
        !whole.is_empty() && whole.bytes().all(|byte| byte.is_ascii_digit()),
        "PROVE cost cap must be an unsigned decimal amount"
    );
    ensure!(
        fractional.bytes().all(|byte| byte.is_ascii_digit()) && fractional.len() <= 18,
        "PROVE cost cap supports at most 18 decimal places"
    );
    let whole = whole
        .parse::<u128>()
        .context("PROVE cost cap does not fit u128")?;
    let mut fractional_value = if fractional.is_empty() {
        0
    } else {
        fractional
            .parse::<u128>()
            .context("parsing fractional PROVE cost cap")?
    };
    for _ in fractional.len()..18 {
        fractional_value = fractional_value
            .checked_mul(10)
            .context("PROVE cost cap overflow")?;
    }
    let amount = whole
        .checked_mul(PROVE_WEI)
        .and_then(|base| base.checked_add(fractional_value))
        .context("PROVE cost cap overflow")?;
    ensure!(amount != 0, "PROVE cost cap must be positive");
    Ok(amount)
}

fn format_prove(wei: u128) -> String {
    let whole = wei / PROVE_WEI;
    let fractional = wei % PROVE_WEI;
    if fractional == 0 {
        return whole.to_string();
    }
    let fractional = format!("{fractional:018}");
    format!("{whole}.{}", fractional.trim_end_matches('0'))
}

fn verify_and_save(
    prover: &NetworkProver,
    proving_key: &sp1_sdk::SP1ProvingKey,
    proof: &SP1ProofWithPublicValues,
    expected_public_values: &[u8],
    proof_path: &Path,
    evm_proof_path: &Path,
) -> Result<()> {
    ensure!(
        matches!(&proof.proof, SP1Proof::Groth16(_)),
        "returned proof is not Groth16"
    );
    ensure!(
        proof.public_values.as_slice() == expected_public_values,
        "proof public values do not match the exact 352-byte release fixture"
    );
    prover
        .verify(proof, proving_key.verifying_key(), None)
        .context("verifying downloaded Groth16 proof locally with SP1")?;
    let evm_bytes = proof.bytes();
    ensure!(
        evm_bytes.starts_with(&GROTH16_ROUTE_SELECTOR),
        "EVM proof bytes do not begin with the pinned Groth16 route selector"
    );
    save_or_verify_sdk_proof(proof_path, proof)?;
    write_or_verify_text(
        evm_proof_path,
        &format!("0x{}\n", hex::encode(evm_bytes)),
        "EVM proof",
    )?;
    println!("public values: 0x{}", hex::encode(expected_public_values));
    Ok(())
}

fn save_or_verify_sdk_proof(path: &Path, proof: &SP1ProofWithPublicValues) -> Result<()> {
    if path.exists() {
        let existing = SP1ProofWithPublicValues::load(path)
            .with_context(|| format!("loading existing SDK proof from {}", path.display()))?;
        ensure!(
            existing.public_values.as_slice() == proof.public_values.as_slice()
                && existing.bytes() == proof.bytes()
                && existing.sp1_version == proof.sp1_version,
            "existing SDK proof differs from the verified network proof"
        );
        return Ok(());
    }
    ensure_parent(path)?;
    proof
        .save(path)
        .with_context(|| format!("saving SDK proof to {}", path.display()))?;
    fs::File::open(path)?.sync_all()?;
    sync_parent(path)
}

fn write_or_verify_text(path: &Path, value: &str, name: &str) -> Result<()> {
    if path.exists() {
        let existing = fs::read_to_string(path)
            .with_context(|| format!("reading existing {name} from {}", path.display()))?;
        ensure!(
            existing == value,
            "existing {name} differs from the verified value"
        );
        return Ok(());
    }
    ensure_parent(path)?;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .with_context(|| format!("creating {name} at {}", path.display()))?;
    file.write_all(value.as_bytes())?;
    file.sync_all()?;
    sync_parent(path)
}

async fn evm_verify(elf_path: &Path, vkey_path: &Path, proof_path: &Path) -> Result<()> {
    let release = load_release(elf_path, vkey_path)?;
    let proof = SP1ProofWithPublicValues::load(proof_path)
        .with_context(|| format!("loading SP1 proof from {}", proof_path.display()))?;
    ensure!(
        matches!(&proof.proof, SP1Proof::Groth16(_)),
        "EVM verification requires a Groth16 proof"
    );
    ensure!(
        proof.public_values.as_slice() == release.expected_public_values,
        "proof public values do not match the fixed release fixture"
    );
    let proof_bytes = proof.bytes();
    ensure!(
        proof_bytes.starts_with(&GROTH16_ROUTE_SELECTOR),
        "EVM proof bytes do not begin with the pinned Groth16 route selector"
    );
    let gateway = Address::from_str(GROTH16_GATEWAY).context("parsing pinned Groth16 gateway")?;
    let call = ISP1Verifier::verifyProofCall {
        programVKey: B256::from(release.expected_vkey),
        publicValues: Bytes::copy_from_slice(&release.expected_public_values),
        proofBytes: Bytes::from(proof_bytes),
    };
    let rpc_url = env::var("EVM_RPC_URL").context("EVM_RPC_URL must be set")?;
    let http = reqwest::Client::builder()
        .build()
        .context("building EVM JSON-RPC client")?;
    let chain_id = json_rpc(&http, &rpc_url, "eth_chainId", json!([])).await?;
    let chain_id = parse_json_rpc_quantity(&chain_id, "chain ID")?;
    ensure!(
        chain_id == ETHEREUM_MAINNET_CHAIN_ID,
        "EVM_RPC_URL must be Ethereum mainnet (chain ID 1), got {chain_id}"
    );
    let result = json_rpc(
        &http,
        &rpc_url,
        "eth_call",
        json!([{
            "to": format!("{gateway:#x}"),
            "data": format!("0x{}", hex::encode(call.abi_encode())),
        }, "latest"]),
    )
    .await?;
    ensure!(
        result.as_str() == Some("0x"),
        "successful void verifier call must return 0x, got {result}"
    );
    println!("EVM verification simulation: passed");
    println!("EVM transaction broadcast: no");
    println!("chain: Ethereum mainnet ({chain_id})");
    println!("Groth16 gateway: {gateway:#x}");
    println!("program vkey: {APPROVED_PROGRAM_VKEY}");
    Ok(())
}

async fn json_rpc(
    client: &reqwest::Client,
    rpc_url: &str,
    method: &str,
    params: Value,
) -> Result<Value> {
    let response = client
        .post(rpc_url)
        .json(&json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}))
        .send()
        .await
        .with_context(|| format!("sending {method} JSON-RPC request"))?
        .error_for_status()
        .with_context(|| format!("{method} JSON-RPC HTTP failure"))?;
    let body: Value = response
        .json()
        .await
        .with_context(|| format!("decoding {method} JSON-RPC response"))?;
    if let Some(error) = body.get("error") {
        bail!("{method} JSON-RPC error: {error}");
    }
    body.get("result")
        .cloned()
        .with_context(|| format!("{method} JSON-RPC response omitted result"))
}

fn parse_json_rpc_quantity(value: &Value, name: &str) -> Result<u64> {
    let text = value
        .as_str()
        .with_context(|| format!("{name} JSON-RPC result was not a string"))?;
    let digits = text
        .strip_prefix("0x")
        .or_else(|| text.strip_prefix("0X"))
        .with_context(|| format!("{name} JSON-RPC result was not a hex quantity: {text}"))?;
    ensure!(
        !digits.is_empty(),
        "{name} JSON-RPC result was an empty hex quantity"
    );
    u64::from_str_radix(digits, 16)
        .with_context(|| format!("parsing {name} JSON-RPC quantity: {text}"))
}

fn decode_32(value: &str, name: &str) -> Result<[u8; 32]> {
    let digits = value
        .strip_prefix("0x")
        .or_else(|| value.strip_prefix("0X"))
        .unwrap_or(value);
    let bytes = hex::decode(digits).with_context(|| format!("decoding {name}"))?;
    bytes
        .try_into()
        .map_err(|bytes: Vec<u8>| anyhow::anyhow!("{name} must be 32 bytes, got {}", bytes.len()))
}

fn unix_time() -> Result<u64> {
    Ok(SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .context("system clock is before the Unix epoch")?
        .as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_release() -> ReleaseInputs {
        ReleaseInputs {
            elf: include_bytes!("../../artifacts/chainjump-program").to_vec(),
            witness: decode_fixture(
                FIXTURE_WITNESS_HEX,
                FIXTURE_WITNESS_BYTES,
                FIXTURE_WITNESS_SHA256,
                "witness",
            )
            .unwrap(),
            expected_public_values: decode_fixture(
                FIXTURE_PUBLIC_VALUES_HEX,
                FIXTURE_PUBLIC_VALUES_BYTES,
                FIXTURE_PUBLIC_VALUES_SHA256,
                "public values",
            )
            .unwrap(),
            expected_vkey: decode_32(APPROVED_PROGRAM_VKEY, "vkey").unwrap(),
            expected_network_vk_hash: decode_32(APPROVED_NETWORK_VK_HASH, "network hash").unwrap(),
        }
    }

    fn shaped_signed_request(release: &ReleaseInputs) -> SignedProofRequest {
        let public_values_hash =
            SP1PublicValues::from(release.expected_public_values.as_slice()).hash();
        SignedProofRequest(RequestProofRequest {
            format: MessageFormat::Binary.into(),
            signature: vec![0x11; NETWORK_SIGNATURE_BYTES],
            body: Some(RequestProofRequestBody {
                nonce: 7,
                version: format!("sp1-{SP1_CIRCUIT_VERSION}"),
                vk_hash: release.expected_network_vk_hash.to_vec(),
                mode: ProofMode::Groth16.into(),
                strategy: FulfillmentStrategy::Auction.into(),
                stdin_uri: "s3://public-test-fixture".to_owned(),
                deadline: 123,
                cycle_limit: CYCLE_LIMIT,
                gas_limit: PGU_LIMIT,
                min_auction_period: MINIMUM_AUCTION_PERIOD_SECONDS,
                whitelist: test_prover_whitelist()
                    .unwrap()
                    .iter()
                    .map(|address| address.to_vec())
                    .collect(),
                domain: vec![0x22; 32],
                auctioneer: vec![0x33; Address::len_bytes()],
                executor: vec![0x44; Address::len_bytes()],
                verifier: vec![0x55; Address::len_bytes()],
                treasury: vec![0x66; Address::len_bytes()],
                public_values_hash: Some(public_values_hash.to_vec()),
                base_fee: "1".to_owned(),
                max_price_per_pgu: "2".to_owned(),
                variant: TransactionVariant::RequestVariant.into(),
                stdin_private: false,
            }),
        })
    }

    #[test]
    fn tool_scope_is_explicit() {
        assert!(TOOL_SCOPE_NOTICE.contains("testing"));
        assert!(TOOL_SCOPE_NOTICE.contains("no role in the Chainjump protocol"));
    }

    #[test]
    fn fixed_fixtures_match_the_release_manifest() {
        let witness = decode_fixture(
            FIXTURE_WITNESS_HEX,
            FIXTURE_WITNESS_BYTES,
            FIXTURE_WITNESS_SHA256,
            "witness",
        )
        .unwrap();
        let public_values = decode_fixture(
            FIXTURE_PUBLIC_VALUES_HEX,
            FIXTURE_PUBLIC_VALUES_BYTES,
            FIXTURE_PUBLIC_VALUES_SHA256,
            "public values",
        )
        .unwrap();
        assert_eq!(witness.len(), 1_038);
        assert_eq!(public_values.len(), 352);
    }

    #[test]
    fn test_whitelist_is_explicit_and_well_formed() {
        let whitelist = test_prover_whitelist().unwrap();
        assert_eq!(whitelist.len(), 6);
    }

    #[test]
    fn signed_request_roundtrip_is_fixed_and_bounded() {
        let release = test_release();
        let whitelist = test_prover_whitelist().unwrap();
        let signed = shaped_signed_request(&release);
        validate_signed_request(&signed, &release, &whitelist).unwrap();
        let encoded = signed.encode();
        let mut decoded = SignedProofRequest::decode(&encoded).unwrap();
        validate_signed_request(&decoded, &release, &whitelist).unwrap();
        decoded.0.body.as_mut().unwrap().cycle_limit += 1;
        assert!(validate_signed_request(&decoded, &release, &whitelist).is_err());
    }

    #[test]
    fn retained_release_elf_is_approved() {
        validate_elf(include_bytes!("../../artifacts/chainjump-program")).unwrap();
    }

    #[test]
    fn unapproved_elf_is_rejected() {
        assert!(validate_elf(b"not the reviewed Chainjump ELF").is_err());
    }

    #[test]
    fn approved_vkey_is_fixed_width() {
        assert_eq!(decode_32(APPROVED_PROGRAM_VKEY, "vkey").unwrap().len(), 32);
        assert_eq!(
            decode_32(APPROVED_NETWORK_VK_HASH, "network hash")
                .unwrap()
                .len(),
            32
        );
    }

    #[tokio::test]
    async fn network_and_evm_program_identities_match_the_release_elf() {
        let release = test_release();
        let prover = metered_local_executor().await;
        let proving_key = prover.setup(Elf::from(release.elf.clone())).await.unwrap();
        assert_eq!(
            decode_32(&proving_key.verifying_key().bytes32(), "derived vkey").unwrap(),
            release.expected_vkey
        );
        assert_eq!(
            NetworkClient::get_vk_hash(proving_key.verifying_key())
                .unwrap()
                .as_slice(),
            release.expected_network_vk_hash
        );
    }

    #[test]
    fn verifier_call_uses_the_canonical_selector() {
        assert_eq!(
            hex::encode(ISP1Verifier::verifyProofCall::SELECTOR),
            "41493c60"
        );
    }

    #[test]
    fn exact_prove_amounts_are_parsed_without_floating_point() {
        assert_eq!(parse_prove("1").unwrap(), PROVE_WEI);
        assert_eq!(parse_prove("0.000000000000000001").unwrap(), 1);
        assert_eq!(parse_prove("12.5").unwrap(), 12 * PROVE_WEI + PROVE_WEI / 2);
        assert!(parse_prove("0").is_err());
        assert!(parse_prove("1.0000000000000000001").is_err());
        assert!(parse_prove("-1").is_err());
    }

    #[test]
    fn ethereum_chain_id_quantity_is_mainnet() {
        assert_eq!(
            parse_json_rpc_quantity(&Value::String("0x1".to_owned()), "chain ID").unwrap(),
            1
        );
        assert!(parse_json_rpc_quantity(&Value::String("1".to_owned()), "chain ID").is_err());
    }

    #[test]
    fn pending_request_journal_cannot_be_resumed_as_an_id() {
        let path = env::temp_dir().join(format!(
            "chainjump-network-prover-request-{}",
            std::process::id()
        ));
        let _ = fs::remove_file(&path);
        prepare_request_journal(&path).unwrap();
        assert!(read_request_id(&path).is_err());
        let request_id = B256::from([0xabu8; 32]);
        replace_request_journal(&path, request_id).unwrap();
        assert_eq!(read_request_id(&path).unwrap(), request_id);
        fs::remove_file(path).unwrap();
    }
}
