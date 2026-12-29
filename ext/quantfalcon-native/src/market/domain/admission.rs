// SPDX-License-Identifier: GPL-3.0-only
use super::{
    DepthSnapshot, DomainError, HistoricalTimeshare, Instrument, Kline, QuoteSnapshot,
    SessionStatistics, Tick, UtcMillis, Validate,
};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct ProviderId(String);

impl ProviderId {
    pub(crate) fn new(id: &str) -> Result<Self, DomainError> {
        let id = id.trim();
        if id.is_empty() || id.len() > 128 || !id.bytes().all(|c| c.is_ascii_graphic()) {
            return Err(DomainError::InvalidMetadata);
        }
        Ok(Self(id.to_owned()))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Generation(pub(crate) u64);

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct SessionKey {
    pub(crate) provider_id: ProviderId,
    pub(crate) generation: Generation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Authorization {
    Unverified,
    Offline,
    Live,
    Historical,
    LiveAndHistorical,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProviderReadiness {
    AwaitingApplication,
    MarketDataReady,
    Closed,
}

/// Pure admission state. Only the trusted provider boundary can assert application readiness.
/// There is deliberately no constructor or transition from TCP or transport state.
#[derive(Debug)]
pub(crate) struct ProviderSession {
    key: SessionKey,
    authorization: Authorization,
    readiness: ProviderReadiness,
}

impl ProviderSession {
    pub(crate) fn new(key: SessionKey, authorization: Authorization) -> Self {
        Self {
            key,
            authorization,
            readiness: ProviderReadiness::AwaitingApplication,
        }
    }

    pub(crate) fn key(&self) -> &SessionKey {
        &self.key
    }

    pub(crate) fn readiness(&self) -> ProviderReadiness {
        self.readiness
    }

    /// Call only after the configured provider positively verifies its application/data session.
    /// For an offline provider this is successful validation of the configured dataset.
    pub(crate) fn confirm_application_ready(&mut self) -> Result<(), DomainError> {
        if self.readiness == ProviderReadiness::Closed {
            return Err(DomainError::InactiveGeneration);
        }
        if self.authorization == Authorization::Unverified {
            return Err(DomainError::Unauthorized);
        }
        self.readiness = ProviderReadiness::MarketDataReady;
        Ok(())
    }

    pub(crate) fn close(&mut self) {
        self.readiness = ProviderReadiness::Closed;
    }

    fn check_key(&self, key: &SessionKey) -> Result<(), DomainError> {
        if self.key.provider_id != key.provider_id {
            return Err(DomainError::ProviderMismatch);
        }
        if self.key.generation != key.generation || self.readiness == ProviderReadiness::Closed {
            return Err(DomainError::InactiveGeneration);
        }
        Ok(())
    }

    fn require_ready(&self) -> Result<(), DomainError> {
        if self.readiness == ProviderReadiness::Closed {
            return Err(DomainError::InactiveGeneration);
        }
        if self.authorization == Authorization::Unverified {
            return Err(DomainError::Unauthorized);
        }
        if self.readiness != ProviderReadiness::MarketDataReady {
            return Err(DomainError::ProviderNotReady);
        }
        Ok(())
    }

    pub(crate) fn confirmed_live_push(&self) -> Result<OriginEvidence, DomainError> {
        self.network_evidence(NetworkSource::LivePush)
    }

    /// The caller attests the decoded response was received from the authorized provider
    /// and matched to its actual historical request. The domain does not inspect wire data.
    pub(crate) fn matched_historical_response(&self) -> Result<OriginEvidence, DomainError> {
        self.network_evidence(NetworkSource::HistoricalNetwork)
    }

    fn network_evidence(&self, source: NetworkSource) -> Result<OriginEvidence, DomainError> {
        self.require_network(source)?;
        Ok(OriginEvidence::Network(NetworkEvidence {
            source,
            session: self.key.clone(),
        }))
    }

    fn require_network(&self, source: NetworkSource) -> Result<(), DomainError> {
        self.require_ready()?;
        match (self.authorization, source) {
            (Authorization::Live, NetworkSource::LivePush)
            | (Authorization::Historical, NetworkSource::HistoricalNetwork)
            | (Authorization::LiveAndHistorical, _) => Ok(()),
            _ => Err(DomainError::Unauthorized),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum MarketDataSource {
    TestData,
    LivePush,
    HistoricalNetwork,
    LocalFile,
    LocalHistoricalMemoryCache,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum DataMode {
    Native,
    Replay { run_id: u64 },
    Fixture,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NetworkSource {
    LivePush,
    HistoricalNetwork,
}

/// A session-bound assertion with private source and session fields; it cannot be relabeled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NetworkEvidence {
    source: NetworkSource,
    session: SessionKey,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum OriginEvidence {
    TestFixture,
    VerifiedLocalFile,
    VerifiedLocalHistoricalSnapshot,
    Network(NetworkEvidence),
}

impl OriginEvidence {
    fn source(&self) -> MarketDataSource {
        match self {
            Self::TestFixture => MarketDataSource::TestData,
            Self::VerifiedLocalFile => MarketDataSource::LocalFile,
            Self::VerifiedLocalHistoricalSnapshot => MarketDataSource::LocalHistoricalMemoryCache,
            Self::Network(NetworkEvidence {
                source: NetworkSource::LivePush,
                ..
            }) => MarketDataSource::LivePush,
            Self::Network(NetworkEvidence {
                source: NetworkSource::HistoricalNetwork,
                ..
            }) => MarketDataSource::HistoricalNetwork,
        }
    }

    fn network_session(&self) -> Option<&SessionKey> {
        match self {
            Self::Network(evidence) => Some(&evidence.session),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Provenance {
    provider_id: ProviderId,
    evidence: OriginEvidence,
    mode: DataMode,
    evidence_id: String,
    captured_at: Option<UtcMillis>,
}

impl Provenance {
    pub(crate) fn new(
        provider_id: ProviderId,
        mode: DataMode,
        evidence: OriginEvidence,
        evidence_id: &str,
        captured_at: Option<UtcMillis>,
    ) -> Result<Self, DomainError> {
        let evidence_id = evidence_id.trim();
        if evidence_id.is_empty() || evidence_id.chars().any(char::is_control) {
            return Err(DomainError::UnverifiedSource);
        }
        let fixture = evidence.source() == MarketDataSource::TestData;
        if matches!(
            (fixture, mode),
            (true, DataMode::Native) | (false, DataMode::Fixture)
        ) {
            return Err(DomainError::InvalidSourceMode);
        }
        if evidence
            .network_session()
            .is_some_and(|session| session.provider_id != provider_id)
        {
            return Err(DomainError::ProviderMismatch);
        }
        Ok(Self {
            provider_id,
            evidence,
            mode,
            evidence_id: evidence_id.to_owned(),
            captured_at,
        })
    }

    pub(crate) fn source(&self) -> MarketDataSource {
        self.evidence.source()
    }

    pub(crate) fn mode(&self) -> DataMode {
        self.mode
    }

    pub(crate) fn provider_id(&self) -> &ProviderId {
        &self.provider_id
    }

    pub(crate) fn network_session(&self) -> Option<&SessionKey> {
        self.evidence.network_session()
    }

    pub(crate) fn evidence_id(&self) -> &str {
        &self.evidence_id
    }

    pub(crate) fn captured_at(&self) -> Option<UtcMillis> {
        self.captured_at
    }

    fn is_native_live(&self) -> bool {
        self.source() == MarketDataSource::LivePush && self.mode == DataMode::Native
    }

    fn same_partition(&self, other: &Self) -> bool {
        self.provider_id == other.provider_id
            && self.mode == other.mode
            && self.evidence == other.evidence
    }

    fn check_realtime(&self, current: &ProviderSession) -> Result<(), DomainError> {
        if !self.is_native_live() {
            return Err(DomainError::NonRealtimeSource);
        }
        let session = self
            .evidence
            .network_session()
            .ok_or(DomainError::UnverifiedSource)?;
        current.check_key(session)?;
        current.require_network(NetworkSource::LivePush)
    }
}

/// Read-only value whose source is justified and whose normalized fields passed validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Sourced<T> {
    value: T,
    provenance: Provenance,
}

impl<T: Validate> Sourced<T> {
    fn checked(value: T, provenance: Provenance) -> Result<Self, DomainError> {
        value.validate()?;
        Ok(Self { value, provenance })
    }

    pub(crate) fn value(&self) -> &T {
        &self.value
    }

    pub(crate) fn provenance(&self) -> &Provenance {
        &self.provenance
    }
}

// QuoteSnapshot is intentionally excluded: aggregate parts must be sourced before assembly.
pub(crate) trait DirectSource: Validate {
    fn allows_source(_source: MarketDataSource) -> bool {
        true
    }
}

impl DirectSource for Instrument {}
impl DirectSource for Tick {}
impl DirectSource for DepthSnapshot {}
impl DirectSource for SessionStatistics {}
impl DirectSource for Kline {
    fn allows_source(source: MarketDataSource) -> bool {
        source != MarketDataSource::LivePush
    }
}
impl DirectSource for HistoricalTimeshare {
    fn allows_source(source: MarketDataSource) -> bool {
        source != MarketDataSource::LivePush
    }
}
impl DirectSource for MarketDataUpdate {}

impl<T: DirectSource> Sourced<T> {
    pub(crate) fn new(value: T, provenance: Option<Provenance>) -> Result<Self, DomainError> {
        let provenance = provenance.ok_or(DomainError::UnverifiedSource)?;
        if !T::allows_source(provenance.source()) {
            return Err(DomainError::InvalidSourceForRecord);
        }
        Self::checked(value, provenance)
    }
}

impl Sourced<QuoteSnapshot> {
    pub(crate) fn from_quote_parts(
        tick: Option<Sourced<Tick>>,
        depth: Option<Sourced<DepthSnapshot>>,
        statistics: Option<Sourced<SessionStatistics>>,
        aggregate_evidence_id: &str,
    ) -> Result<Self, DomainError> {
        let mut parts = [
            tick.as_ref()
                .map(|record| (&record.value.instrument, &record.provenance)),
            depth
                .as_ref()
                .map(|record| (&record.value.instrument, &record.provenance)),
            statistics
                .as_ref()
                .map(|record| (&record.value.instrument, &record.provenance)),
        ]
        .into_iter()
        .flatten();
        let (key, first) = parts.next().ok_or(DomainError::EmptyPayload)?;
        for (other_key, other) in parts {
            if key != other_key {
                return Err(DomainError::MixedInstruments);
            }
            if !first.same_partition(other) {
                return Err(DomainError::SourcePartitionMismatch);
            }
        }
        let origin = Provenance::new(
            first.provider_id.clone(),
            first.mode,
            first.evidence.clone(),
            aggregate_evidence_id,
            None,
        )?;
        Self::checked(
            QuoteSnapshot {
                instrument: key.clone(),
                tick: tick.map(|part| part.value),
                depth: depth.map(|part| part.value),
                statistics: statistics.map(|part| part.value),
            },
            origin,
        )
    }

    pub(crate) fn validate_realtime(&self, current: &ProviderSession) -> Result<(), DomainError> {
        self.provenance.check_realtime(current)?;
        for receive_timestamp in [
            self.value
                .tick
                .as_ref()
                .map(|record| record.receive_timestamp),
            self.value
                .depth
                .as_ref()
                .map(|record| record.receive_timestamp),
            self.value
                .statistics
                .as_ref()
                .map(|record| record.receive_timestamp),
        ]
        .into_iter()
        .flatten()
        {
            if receive_timestamp.is_none() {
                return Err(DomainError::MissingReceiveTimestamp);
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum MarketDataUpdate {
    Tick(Tick),
    Depth(Box<DepthSnapshot>),
    Statistics(SessionStatistics),
}

impl MarketDataUpdate {
    fn receive_timestamp(&self) -> Option<UtcMillis> {
        match self {
            Self::Tick(tick) => tick.receive_timestamp,
            Self::Depth(depth) => depth.receive_timestamp,
            Self::Statistics(statistics) => statistics.receive_timestamp,
        }
    }
}

impl Validate for MarketDataUpdate {
    fn validate(&self) -> Result<(), DomainError> {
        match self {
            Self::Tick(tick) => tick.validate(),
            Self::Depth(depth) => depth.validate(),
            Self::Statistics(statistics) => statistics.validate(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StreamKey {
    pub(crate) session: SessionKey,
    pub(crate) subscription_id: u64,
    /// Identifies a provider-defined sequence namespace inside a subscription.
    pub(crate) sequence_scope: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ReceiveOrder(pub(crate) u64);

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MarketDataEvent {
    pub(crate) stream: StreamKey,
    pub(crate) source_sequence: Option<u64>,
    pub(crate) receive_order: ReceiveOrder,
    pub(crate) update: Sourced<MarketDataUpdate>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AdmissionLane {
    Realtime,
    NonRealtime,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SequencePolicy {
    Monotonic,
    Contiguous,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SequenceObservation {
    Unsequenced,
    First,
    Advanced,
}

/// A pure order/provenance guard for exactly one input stream and source partition.
pub(crate) struct EventGate {
    stream: StreamKey,
    partition: Provenance,
    lane: AdmissionLane,
    policy: SequencePolicy,
    last_order: Option<ReceiveOrder>,
    last_sequence: Option<u64>,
    requires_recovery: bool,
}

impl EventGate {
    pub(crate) fn new(
        stream: StreamKey,
        partition: Provenance,
        lane: AdmissionLane,
        policy: SequencePolicy,
    ) -> Self {
        Self {
            stream,
            partition,
            lane,
            policy,
            last_order: None,
            last_sequence: None,
            requires_recovery: false,
        }
    }

    /// `current` is the authoritative current provider session, not a session chosen by the event.
    pub(crate) fn admit(
        &mut self,
        current: &ProviderSession,
        event: &MarketDataEvent,
    ) -> Result<SequenceObservation, DomainError> {
        current.check_key(&event.stream.session)?;
        if event.stream != self.stream {
            return Err(DomainError::WrongStream);
        }
        current.require_ready()?;
        let origin = event.update.provenance();
        match self.lane {
            AdmissionLane::Realtime => {
                origin.check_realtime(current)?;
                if event.update.value().receive_timestamp().is_none() {
                    return Err(DomainError::MissingReceiveTimestamp);
                }
            }
            AdmissionLane::NonRealtime if origin.mode() == DataMode::Native => {
                return Err(DomainError::InvalidSourceMode);
            }
            AdmissionLane::NonRealtime => {}
        }
        if !self.partition.same_partition(origin) {
            return Err(DomainError::SourcePartitionMismatch);
        }
        if !matches!(origin.mode(), DataMode::Replay { .. })
            && origin.provider_id != current.key.provider_id
        {
            return Err(DomainError::ProviderMismatch);
        }
        if self.requires_recovery {
            return Err(DomainError::StreamRequiresRecovery);
        }
        if self
            .last_order
            .is_some_and(|last| event.receive_order <= last)
        {
            return Err(DomainError::NonIncreasingReceiveOrder);
        }
        self.last_order = Some(event.receive_order);
        let Some(sequence) = event.source_sequence else {
            return Ok(SequenceObservation::Unsequenced);
        };
        let observation = if let Some(previous) = self.last_sequence {
            if sequence == previous {
                return Err(DomainError::DuplicateSourceSequence(sequence));
            }
            if sequence < previous {
                return Err(DomainError::RegressedSourceSequence {
                    previous,
                    actual: sequence,
                });
            }
            // `sequence > previous`, so previous + 1 fits.
            let expected = previous + 1;
            if self.policy == SequencePolicy::Contiguous && sequence != expected {
                self.requires_recovery = true;
                return Err(DomainError::SourceSequenceGap {
                    expected,
                    actual: sequence,
                });
            }
            SequenceObservation::Advanced
        } else {
            SequenceObservation::First
        };
        self.last_sequence = Some(sequence);
        Ok(observation)
    }
}
