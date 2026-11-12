import {
  Button,
  Callout,
  Checkbox,
  Divider,
  H1,
  H2,
  H3,
  Pill,
  Row,
  Select,
  Spacer,
  Stack,
  Text,
  TextInput,
  useHostTheme,
  useState,
  type CSSProperties,
  type CanvasHostTheme,
} from "cursor/canvas";

type ViewId = "games" | "ranked" | "rooms" | "friends" | "profile" | "room";

const VIEWS: { id: ViewId; label: string }[] = [
  { id: "games", label: "Your games" },
  { id: "ranked", label: "Ranked" },
  { id: "rooms", label: "Custom rooms" },
  { id: "friends", label: "Friends" },
  { id: "profile", label: "Profile" },
  { id: "room", label: "Room (staging)" },
];

const PROFILE = {
  name: "Scott",
  rating: 1042,
  initials: "S",
  record: "18–11–2",
};

const GAME_HISTORY = [
  { when: "Oct 24", title: "1942 Second Edition", powers: "Germany", result: "Win", mode: "Async 48h" },
  { when: "Oct 19", title: "1942 Second Edition", powers: "USA, UK", result: "Loss", mode: "Live" },
  { when: "Oct 12", title: "1942 · Fast dice", powers: "Japan", result: "Win", mode: "Async 24h" },
  { when: "Oct 3", title: "1942 Second Edition", powers: "USSR", result: "Draw", mode: "Live" },
  { when: "Sep 28", title: "1942 Second Edition", powers: "Germany, Italy", result: "Loss", mode: "Async 72h" },
];

const ACTIVE_GAMES = [
  {
    id: "g1",
    title: "1942 Second Edition",
    powers: "Germany, Italy",
    mode: "Async · 48h",
    turn: "Your turn · Purchase",
    waitingOnYou: true,
    updated: "12m ago",
  },
  {
    id: "g2",
    title: "1942 Second Edition",
    powers: "USA",
    mode: "Live",
    turn: "Japan · Combat move",
    waitingOnYou: false,
    updated: "Active now",
  },
  {
    id: "g3",
    title: "1942 · Fast dice",
    powers: "USSR",
    mode: "Async · 24h",
    turn: "UK · Noncombat",
    waitingOnYou: false,
    updated: "3h ago",
  },
];

const QUEUES = [
  { id: "1942se", name: "1942 Second Edition", players: 128, eta: "~2 min" },
  { id: "1942se-fast", name: "1942 · Fast dice", players: 14, eta: "~6 min" },
];

const ROOMS = [
  { name: "Pacific scratch", host: "Mira", seats: "3/5", mode: "Async 48h", open: true },
  { name: "Full table casual", host: "Jon", seats: "5/5", mode: "Live", open: false },
  { name: "Germany + Italy duo", host: "Scott", seats: "2/5", mode: "Live", open: true },
];

const FRIENDS = [
  { name: "Mira", status: "In queue · 1942", online: true },
  { name: "Jon", status: "In room · Pacific scratch", online: true },
  { name: "Elena", status: "Offline · last seen 2d", online: false },
  { name: "Kai", status: "Online · idle", online: true },
];

/** Profile-driven blocs (1942 2e mock). */
const BLOCS: { id: string; label: string; seats: string[] }[] = [
  { id: "axis", label: "Axis", seats: ["Germany", "Japan"] },
  { id: "allies", label: "Allies", seats: ["USSR", "UK", "USA"] },
];

type InviteTarget =
  | { kind: "friend"; name: string }
  | { kind: "link"; token: string };

/** One invite reserves N seats; accept/cancel is atomic. */
type InviteBundle = {
  id: string;
  label: string;
  seats: string[];
  target: InviteTarget;
};

type SeatState = {
  name: string;
  taken: string | null;
  you: boolean;
  inviteId: string | null;
};

const ALLIES_INVITE_ID = "inv-allies-1";

const INITIAL_BUNDLES: InviteBundle[] = [
  {
    id: ALLIES_INVITE_ID,
    label: "Allies",
    seats: ["USSR", "UK", "USA"],
    target: { kind: "friend", name: "Kai" },
  },
];

const INITIAL_SEATS: SeatState[] = [
  { name: "Germany", taken: "Scott", you: true, inviteId: null },
  { name: "USSR", taken: null, you: false, inviteId: ALLIES_INVITE_ID },
  { name: "Japan", taken: "Scott", you: true, inviteId: null },
  { name: "UK", taken: null, you: false, inviteId: ALLIES_INVITE_ID },
  { name: "USA", taken: null, you: false, inviteId: ALLIES_INVITE_ID },
];

function frameStyle(theme: CanvasHostTheme): CSSProperties {
  return {
    border: `1px solid ${theme.stroke.secondary}`,
    background: theme.bg.elevated,
    borderRadius: 8,
    overflow: "hidden",
    minHeight: 420,
  };
}

function ChromeBar({
  theme,
  title,
  onProfile,
}: {
  theme: CanvasHostTheme;
  title: string;
  onProfile?: () => void;
}) {
  return (
    <Row
      align="center"
      gap={10}
      style={{
        padding: "10px 14px",
        borderBottom: `1px solid ${theme.stroke.tertiary}`,
        background: theme.fill.tertiary,
      }}
    >
      <Text weight="semibold" style={{ letterSpacing: "0.04em" }}>
        AXIS
      </Text>
      <Text tone="secondary" size="small">
        /
      </Text>
      <Text size="small">{title}</Text>
      <Spacer />
      <Pill size="sm" active={false} onClick={onProfile}>
        {PROFILE.name} · {PROFILE.rating}
      </Pill>
    </Row>
  );
}

function Segmented({
  theme,
  options,
  value,
  onChange,
}: {
  theme: CanvasHostTheme;
  options: { id: string; label: string }[];
  value: string;
  onChange: (id: string) => void;
}) {
  return (
    <Row gap={4} style={{ padding: 3, background: theme.fill.tertiary, borderRadius: 6 }}>
      {options.map((opt) => {
        const active = opt.id === value;
        return (
          <button
            key={opt.id}
            type="button"
            onClick={() => onChange(opt.id)}
            style={{
              border: "none",
              background: active ? theme.bg.elevated : "transparent",
              color: active ? theme.text.primary : theme.text.secondary,
              padding: "6px 12px",
              borderRadius: 4,
              font: "inherit",
              fontSize: 13,
              fontWeight: active ? 600 : 400,
              cursor: "pointer",
            }}
          >
            {opt.label}
          </button>
        );
      })}
    </Row>
  );
}

function QueueCard({
  theme,
  name,
  players,
  eta,
  selected,
  onSelect,
}: {
  theme: CanvasHostTheme;
  name: string;
  players: number;
  eta: string;
  selected: boolean;
  onSelect: () => void;
}) {
  return (
    <button
      type="button"
      onClick={onSelect}
      style={{
        textAlign: "left",
        border: `1px solid ${selected ? theme.accent.primary : theme.stroke.tertiary}`,
        background: selected ? theme.fill.secondary : theme.bg.editor,
        borderRadius: 6,
        padding: "12px 14px",
        cursor: "pointer",
        font: "inherit",
        color: theme.text.primary,
        display: "flex",
        flexDirection: "column",
        gap: 4,
        width: "100%",
      }}
    >
      <Row align="center" gap={8}>
        <Text weight="semibold">{name}</Text>
        {selected ? (
          <Pill size="sm" active>
            Selected
          </Pill>
        ) : null}
      </Row>
      <Text size="small" tone="secondary">
        {players} in queue · ETA {eta}
      </Text>
    </button>
  );
}

function FriendRow({
  theme,
  name,
  status,
  online,
  selected,
  onSelect,
  onRemove,
}: {
  theme: CanvasHostTheme;
  name: string;
  status: string;
  online: boolean;
  selected?: boolean;
  onSelect?: () => void;
  onRemove?: () => void;
}) {
  return (
    <div
      style={{
        display: "flex",
        alignItems: "center",
        gap: 10,
        width: "100%",
        borderRadius: 4,
        padding: "8px 10px",
        background: selected ? theme.fill.secondary : "transparent",
      }}
    >
      <button
        type="button"
        onClick={onSelect}
        style={{
          display: "flex",
          alignItems: "center",
          gap: 10,
          flex: 1,
          minWidth: 0,
          textAlign: "left",
          border: "none",
          background: "transparent",
          color: theme.text.primary,
          font: "inherit",
          cursor: onSelect ? "pointer" : "default",
          padding: 0,
        }}
      >
        <span
          style={{
            width: 8,
            height: 8,
            borderRadius: 99,
            background: online ? theme.accent.primary : theme.stroke.primary,
            flexShrink: 0,
          }}
        />
        <Stack gap={2} style={{ minWidth: 0, flex: 1 }}>
          <Text weight="medium" style={{ fontSize: 13 }}>
            {name}
          </Text>
          <Text size="small" tone="tertiary" truncate>
            {status}
          </Text>
        </Stack>
      </button>
      {onRemove ? (
        <Button variant="ghost" onClick={onRemove}>
          Remove
        </Button>
      ) : null}
    </div>
  );
}

function labelForSeats(names: string[]): string {
  const sorted = [...names].sort();
  const bloc = BLOCS.find(
    (b) => b.seats.length === sorted.length && [...b.seats].sort().every((s, i) => s === sorted[i]),
  );
  if (bloc) return bloc.label;
  if (names.length === 0) return "Select seats";
  if (names.length === 1) return names[0];
  return names.join(" + ");
}

function PowerSeat({
  theme,
  seat,
  bundle,
  host,
  inviteOpen,
  inDraft,
  onToggleDraft,
  onClaim,
  onLeave,
  onKick,
  onInvite,
  onCancelInvite,
}: {
  theme: CanvasHostTheme;
  seat: SeatState;
  bundle: InviteBundle | null;
  host: boolean;
  /** Invite panel open — show checkboxes on open seats to grow/shrink the draft bundle. */
  inviteOpen: boolean;
  inDraft: boolean;
  onToggleDraft: () => void;
  onClaim: () => void;
  onLeave: () => void;
  onKick: () => void;
  onInvite: () => void;
  onCancelInvite: () => void;
}) {
  const pending = seat.taken === null && seat.inviteId !== null;
  const open = seat.taken === null && seat.inviteId === null;
  const border = seat.you
    ? theme.accent.primary
    : pending || inDraft
      ? theme.stroke.secondary
      : theme.stroke.tertiary;
  const bg = seat.you || pending || inDraft ? theme.fill.secondary : theme.bg.editor;

  let status: string;
  if (seat.you) status = `${seat.taken} (you)`;
  else if (seat.taken) status = seat.taken;
  else if (bundle) {
    const who =
      bundle.target.kind === "friend" ? bundle.target.name : `link · ${bundle.seats.length} seats`;
    status = `Reserved · ${bundle.label} invite · ${who}`;
  } else if (inviteOpen && inDraft) status = "In this invite";
  else status = "Open seat";

  return (
    <div
      style={{
        border: `1px solid ${border}`,
        background: bg,
        borderRadius: 6,
        padding: "10px 12px",
        display: "flex",
        flexDirection: "row",
        alignItems: "center",
        gap: 12,
        width: "100%",
        boxSizing: "border-box",
      }}
    >
      {inviteOpen && open ? <Checkbox checked={inDraft} onChange={onToggleDraft} /> : null}
      <div style={{ minWidth: 0, flex: "1 1 auto" }}>
        <div style={{ display: "flex", alignItems: "center", gap: 8, marginBottom: 2, flexWrap: "wrap" }}>
          <Text weight="semibold" style={{ fontSize: 13, margin: 0 }}>
            {seat.name}
          </Text>
          {pending && bundle ? (
            <Pill size="sm" active>
              {bundle.label}
            </Pill>
          ) : null}
        </div>
        <Text size="small" tone="secondary" style={{ margin: 0 }}>
          {status}
        </Text>
      </div>
      <div
        style={{
          display: "flex",
          flexDirection: "row",
          alignItems: "center",
          justifyContent: "flex-end",
          gap: 6,
          flex: "0 0 auto",
          marginLeft: "auto",
        }}
      >
        {!inviteOpen && open ? <Button variant="secondary" onClick={onClaim}>Claim</Button> : null}
        {!inviteOpen && open && host ? (
          <Button variant="ghost" onClick={onInvite}>
            Invite
          </Button>
        ) : null}
        {!inviteOpen && pending && host ? (
          <Button variant="ghost" onClick={onCancelInvite}>
            Cancel invite
          </Button>
        ) : null}
        {!inviteOpen && pending && !host ? <Pill size="sm">Locked</Pill> : null}
        {!inviteOpen && seat.you ? (
          <Button variant="ghost" onClick={onLeave}>
            Leave
          </Button>
        ) : null}
        {!inviteOpen && seat.taken && !seat.you && host ? (
          <Button variant="ghost" onClick={onKick}>
            Kick
          </Button>
        ) : null}
        {!inviteOpen && seat.taken && !seat.you && !host ? <Pill size="sm">Taken</Pill> : null}
      </div>
    </div>
  );
}

function InvitePanel({
  theme,
  label,
  seats,
  onClose,
  onInviteFriend,
  onCreateLink,
}: {
  theme: CanvasHostTheme;
  label: string;
  seats: string[];
  onClose: () => void;
  onInviteFriend: (name: string) => void;
  onCreateLink: () => void;
}) {
  const [tab, setTab] = useState<"friend" | "link">("friend");
  const [picked, setPicked] = useState<string | null>(null);
  const [linkCreated, setLinkCreated] = useState(false);
  const sampleLink = `https://axis.example/i/b-${seats.length}x`;
  const seatList = seats.join(", ");

  return (
    <div
      style={{
        border: `1px solid ${theme.stroke.secondary}`,
        borderRadius: 8,
        padding: 14,
        background: theme.bg.elevated,
        display: "flex",
        flexDirection: "column",
        gap: 12,
      }}
    >
      <Row align="center" gap={8}>
        <Text weight="semibold">Invite · {label}</Text>
        <Spacer />
        <Button variant="ghost" onClick={onClose}>
          Close
        </Button>
      </Row>
      <Text size="small" tone="secondary">
        Check more open seats on the left to grow this bundle before sending. Accept claims all reserved seats;
        cancel frees the whole bundle.
      </Text>
      <div
        style={{
          border: `1px solid ${theme.stroke.tertiary}`,
          borderRadius: 6,
          padding: "8px 10px",
          background: theme.bg.editor,
        }}
      >
        <Text size="small" weight="medium">
          {seats.length === 0 ? "No seats selected yet" : seatList}
        </Text>
      </div>
      <Segmented
        theme={theme}
        value={tab}
        onChange={(id) => setTab(id as "friend" | "link")}
        options={[
          { id: "friend", label: "Friend" },
          { id: "link", label: "Invite link" },
        ]}
      />
      {tab === "friend" ? (
        <Stack gap={8}>
          <Stack
            gap={2}
            style={{
              border: `1px solid ${theme.stroke.tertiary}`,
              borderRadius: 6,
              padding: 4,
              background: theme.bg.editor,
              maxHeight: 160,
              overflow: "auto",
            }}
          >
            {FRIENDS.filter((f) => f.online).map((f) => (
              <div key={f.name}>
                <FriendRow
                  theme={theme}
                  name={f.name}
                  status={f.status}
                  online={f.online}
                  selected={picked === f.name}
                  onSelect={() => setPicked(f.name)}
                />
              </div>
            ))}
          </Stack>
          <Row gap={8}>
            <Button
              variant="primary"
              disabled={!picked || seats.length === 0}
              onClick={() => {
                if (picked) onInviteFriend(picked);
              }}
            >
              Send invite
            </Button>
            <Text size="small" tone="tertiary">
              Online friends only in this mock
            </Text>
          </Row>
        </Stack>
      ) : (
        <Stack gap={10}>
          {!linkCreated ? (
            <>
              <Text size="small" tone="secondary">
                One-time link claims all listed seats for whoever opens it while signed in.
              </Text>
              <Button
                variant="primary"
                disabled={seats.length === 0}
                onClick={() => {
                  setLinkCreated(true);
                  onCreateLink();
                }}
              >
                Create invite link
              </Button>
            </>
          ) : (
            <>
              <Text size="small" tone="secondary">
                Link created — bundle reserved. Copy and share:
              </Text>
              <div
                style={{
                  border: `1px solid ${theme.stroke.tertiary}`,
                  borderRadius: 6,
                  padding: "8px 10px",
                  background: theme.bg.editor,
                  fontSize: 12,
                  color: theme.text.secondary,
                  wordBreak: "break-all",
                }}
              >
                {sampleLink}
              </div>
              <Row gap={8}>
                <Button variant="secondary" onClick={onClose}>
                  Done
                </Button>
                <Text size="small" tone="tertiary">
                  Copy is mocked
                </Text>
              </Row>
            </>
          )}
        </Stack>
      )}
    </div>
  );
}

function ChatPane({ theme, compact }: { theme: CanvasHostTheme; compact?: boolean }) {
  return (
    <Stack gap={8} style={{ flex: 1, minHeight: compact ? 160 : 220 }}>
      <Text weight="semibold" size="small">
        Room chat
      </Text>
      <div
        style={{
          flex: 1,
          border: `1px solid ${theme.stroke.tertiary}`,
          borderRadius: 6,
          padding: 10,
          background: theme.bg.editor,
          display: "flex",
          flexDirection: "column",
          gap: 8,
        }}
      >
        <Text size="small" tone="tertiary">
          Mira joined Japan
        </Text>
        <Text size="small">
          <Text as="span" tone="secondary">
            Scott:
          </Text>{" "}
          Looking for UK/USA
        </Text>
        <Text size="small">
          <Text as="span" tone="secondary">
            Mira:
          </Text>{" "}
          I can stay Japan
        </Text>
      </div>
      <Row gap={8}>
        <TextInput placeholder="Message room…" style={{ flex: 1 }} />
        <Button variant="secondary">Send</Button>
      </Row>
    </Stack>
  );
}

function OptionsPane({ theme, host }: { theme: CanvasHostTheme; host: boolean }) {
  const [profile, setProfile] = useState("1942");
  const [dice, setDice] = useState("server");
  return (
    <Stack gap={8}>
      <Row align="center" gap={8}>
        <Text weight="semibold" size="small">
          Game options
        </Text>
        <Pill size="sm" active={host}>
          {host ? "Host can edit" : "Readonly"}
        </Pill>
      </Row>
      <Stack gap={8}>
        <Stack gap={4}>
          <Text size="small" tone="secondary">
            Profile
          </Text>
          {host ? (
            <Select
              value={profile}
              onChange={setProfile}
              options={[
                { value: "1942", label: "1942 Second Edition" },
                { value: "1942-fast", label: "1942 · Fast dice" },
              ]}
            />
          ) : (
            <Text size="small">1942 Second Edition</Text>
          )}
        </Stack>
        <Stack gap={4}>
          <Text size="small" tone="secondary">
            Dice
          </Text>
          {host ? (
            <Select
              value={dice}
              onChange={setDice}
              options={[
                { value: "server", label: "Server-rolled" },
                { value: "client", label: "Client-rolled" },
              ]}
            />
          ) : (
            <Text size="small">Server-rolled</Text>
          )}
        </Stack>
        <Row justify="space-between" align="center">
          <Text size="small" tone="secondary">
            Tech
          </Text>
          <Text size="small">Off</Text>
        </Row>
        <Row justify="space-between" align="center">
          <Text size="small" tone="secondary">
            Bid
          </Text>
          <Text size="small">None</Text>
        </Row>
      </Stack>
    </Stack>
  );
}

function RankedFilters({
  theme,
  pace,
  setPace,
  asyncWindow,
  setAsyncWindow,
}: {
  theme: CanvasHostTheme;
  pace: string;
  setPace: (v: string) => void;
  asyncWindow: string;
  setAsyncWindow: (v: string) => void;
}) {
  return (
    <Stack gap={10}>
      <Stack gap={6}>
        <Text size="small" tone="secondary">
          Pace
        </Text>
        <Segmented
          theme={theme}
          value={pace}
          onChange={setPace}
          options={[
            { id: "live", label: "Live" },
            { id: "async", label: "Async" },
          ]}
        />
      </Stack>
      {pace === "async" ? (
        <Stack gap={6}>
          <Text size="small" tone="secondary">
            Move deadline
          </Text>
          <Segmented
            theme={theme}
            value={asyncWindow}
            onChange={setAsyncWindow}
            options={[
              { id: "24h", label: "24h" },
              { id: "48h", label: "48h" },
              { id: "72h", label: "72h" },
            ]}
          />
        </Stack>
      ) : null}
    </Stack>
  );
}

function RailShell({
  theme,
  view,
  setView,
  children,
}: {
  theme: CanvasHostTheme;
  view: ViewId;
  setView: (v: ViewId) => void;
  children?: any;
}) {
  const waitingCount = ACTIVE_GAMES.filter((g) => g.waitingOnYou).length;
  const nav: { id: ViewId; label: string; badge?: string }[] = [
    { id: "games", label: "Your games", badge: String(ACTIVE_GAMES.length) },
    { id: "ranked", label: "Ranked" },
    { id: "rooms", label: "Custom" },
    { id: "friends", label: "Friends" },
  ];
  const onlineFriends = FRIENDS.filter((f) => f.online);

  return (
    <div style={frameStyle(theme)}>
      <ChromeBar theme={theme} title="Lobby" onProfile={() => setView("profile")} />
      <div style={{ display: "grid", gridTemplateColumns: "168px 1fr", minHeight: 420 }}>
        <Stack
          gap={4}
          style={{
            padding: 10,
            borderRight: `1px solid ${theme.stroke.tertiary}`,
            background: theme.fill.quaternary,
            justifyContent: "space-between",
          }}
        >
          <Stack gap={4}>
            <Text size="small" tone="tertiary" style={{ padding: "4px 8px" }}>
              HOME
            </Text>
            {nav.map((item) => {
              const active = view === item.id;
              return (
                <button
                  key={item.id}
                  type="button"
                  onClick={() => setView(item.id)}
                  style={{
                    textAlign: "left",
                    border: "none",
                    borderRadius: 4,
                    padding: "8px 10px",
                    font: "inherit",
                    fontSize: 13,
                    fontWeight: active || item.id === "games" ? 600 : 400,
                    background: active ? theme.fill.secondary : "transparent",
                    color: theme.text.primary,
                    cursor: "pointer",
                    display: "flex",
                    alignItems: "center",
                    justifyContent: "space-between",
                    gap: 8,
                  }}
                >
                  <span>{item.label}</span>
                  {item.badge ? (
                    <span
                      style={{
                        fontSize: 11,
                        fontWeight: 600,
                        color: waitingCount > 0 && item.id === "games" ? theme.accent.primary : theme.text.tertiary,
                      }}
                    >
                      {item.badge}
                      {item.id === "games" && waitingCount > 0 ? ` · ${waitingCount}` : ""}
                    </span>
                  ) : null}
                </button>
              );
            })}
            <Divider />
            <Text size="small" tone="tertiary" style={{ padding: "4px 8px" }}>
              ONLINE · {onlineFriends.length}
            </Text>
            {onlineFriends.map((f) => (
              <div key={f.name}>
                <FriendRow
                  theme={theme}
                  name={f.name}
                  status={f.status}
                  online={f.online}
                  onSelect={() => setView("friends")}
                />
              </div>
            ))}
          </Stack>
          <button
            type="button"
            onClick={() => setView("profile")}
            style={{
              textAlign: "left",
              border: `1px solid ${view === "profile" ? theme.accent.primary : theme.stroke.tertiary}`,
              borderRadius: 6,
              padding: "8px 10px",
              font: "inherit",
              background: view === "profile" ? theme.fill.secondary : theme.bg.editor,
              color: theme.text.primary,
              cursor: "pointer",
              display: "flex",
              alignItems: "center",
              gap: 10,
              marginTop: 8,
            }}
          >
            <span
              style={{
                width: 28,
                height: 28,
                borderRadius: 99,
                background: theme.fill.tertiary,
                border: `1px solid ${theme.stroke.secondary}`,
                display: "inline-flex",
                alignItems: "center",
                justifyContent: "center",
                fontSize: 12,
                fontWeight: 600,
                flexShrink: 0,
              }}
            >
              {PROFILE.initials}
            </span>
            <Stack gap={1} style={{ minWidth: 0 }}>
              <Text weight="semibold" style={{ fontSize: 12 }}>
                {PROFILE.name}
              </Text>
              <Text size="small" tone="tertiary">
                Profile · {PROFILE.rating}
              </Text>
            </Stack>
          </button>
        </Stack>
        <div style={{ padding: 16, minWidth: 0 }}>{children}</div>
      </div>
    </div>
  );
}

function ProfileView({ theme }: { theme: CanvasHostTheme }) {
  const [editingIcon, setEditingIcon] = useState(false);

  return (
    <Stack gap={18}>
      <Row align="center" gap={16}>
        <div style={{ position: "relative" }}>
          <div
            style={{
              width: 72,
              height: 72,
              borderRadius: 99,
              background: theme.fill.tertiary,
              border: `1px solid ${theme.stroke.secondary}`,
              display: "flex",
              alignItems: "center",
              justifyContent: "center",
              fontSize: 28,
              fontWeight: 600,
              color: theme.text.primary,
            }}
          >
            {PROFILE.initials}
          </div>
          <div style={{ position: "absolute", right: -4, bottom: -4 }}>
            <Button variant="secondary" onClick={() => setEditingIcon((v) => !v)}>
              Edit
            </Button>
          </div>
        </div>
        <Stack gap={4} style={{ flex: 1 }}>
          <H2 style={{ margin: 0 }}>{PROFILE.name}</H2>
          <Row align="center" gap={8} wrap>
            <Text weight="semibold">Rating {PROFILE.rating}</Text>
            <Pill size="sm">{PROFILE.record}</Pill>
          </Row>
          <Text size="small" tone="tertiary">
            Ranked W–L–D · avatar is initials until a custom icon is set
          </Text>
        </Stack>
      </Row>

      {editingIcon ? (
        <Callout tone="neutral" title="Edit profile icon">
          Placeholder for upload / pick-from-set. Confirming would replace the initials glyph.
          <Row gap={8} style={{ marginTop: 8 }}>
            <Button variant="primary" onClick={() => setEditingIcon(false)}>
              Save
            </Button>
            <Button variant="ghost" onClick={() => setEditingIcon(false)}>
              Cancel
            </Button>
          </Row>
        </Callout>
      ) : null}

      <Divider />

      <Stack gap={10}>
        <Row align="center" gap={8}>
          <H3 style={{ margin: 0 }}>Game history</H3>
          <Pill size="sm">{GAME_HISTORY.length} recent</Pill>
        </Row>
        <Stack gap={6}>
          {GAME_HISTORY.map((entry) => (
            <div
              key={`${entry.when}-${entry.title}-${entry.powers}`}
              style={{
                display: "grid",
                gridTemplateColumns: "64px 1fr auto auto",
                gap: 12,
                alignItems: "center",
                border: `1px solid ${theme.stroke.tertiary}`,
                borderRadius: 6,
                padding: "10px 12px",
                background: theme.bg.editor,
              }}
            >
              <Text size="small" tone="tertiary">
                {entry.when}
              </Text>
              <Stack gap={2}>
                <Text weight="medium" style={{ fontSize: 13 }}>
                  {entry.title}
                </Text>
                <Text size="small" tone="secondary">
                  {entry.powers} · {entry.mode}
                </Text>
              </Stack>
              <Pill size="sm" active={entry.result === "Win"}>
                {entry.result}
              </Pill>
              <Button variant="ghost">Open</Button>
            </div>
          ))}
        </Stack>
      </Stack>
    </Stack>
  );
}

function GamesView({ theme }: { theme: CanvasHostTheme }) {
  const waiting = ACTIVE_GAMES.filter((g) => g.waitingOnYou);
  const rest = ACTIVE_GAMES.filter((g) => !g.waitingOnYou);

  return (
    <Stack gap={16}>
      <Stack gap={4}>
        <H2 style={{ margin: 0 }}>Your games</H2>
        <Text tone="secondary" size="small">
          Resume tables in progress. Waiting-on-you first — this is the lobby home.
        </Text>
      </Stack>

      {waiting.length > 0 ? (
        <Stack gap={8}>
          <Text weight="semibold" size="small">
            Needs you · {waiting.length}
          </Text>
          {waiting.map((game) => (
            <div key={game.id}>
              <GameCard theme={theme} game={game} emphasize />
            </div>
          ))}
        </Stack>
      ) : null}

      <Stack gap={8}>
        {waiting.length > 0 ? (
          <Text weight="semibold" size="small">
            In progress · {rest.length}
          </Text>
        ) : null}
        {rest.map((game) => (
          <div key={game.id}>
            <GameCard theme={theme} game={game} />
          </div>
        ))}
      </Stack>
    </Stack>
  );
}

function GameCard({
  theme,
  game,
  emphasize,
}: {
  theme: CanvasHostTheme;
  game: (typeof ACTIVE_GAMES)[number];
  emphasize?: boolean;
}) {
  return (
    <div
      style={{
        border: `1px solid ${emphasize ? theme.accent.primary : theme.stroke.tertiary}`,
        background: emphasize ? theme.fill.secondary : theme.bg.editor,
        borderRadius: 8,
        padding: "14px 16px",
        display: "flex",
        flexDirection: "column",
        gap: 10,
      }}
    >
      <Row align="start" gap={12}>
        <Stack gap={4} style={{ flex: 1, minWidth: 0 }}>
          <Row align="center" gap={8} wrap>
            <Text weight="semibold">{game.title}</Text>
            <Pill size="sm">{game.mode}</Pill>
            {emphasize ? (
              <Pill size="sm" active>
                Your turn
              </Pill>
            ) : null}
          </Row>
          <Text size="small" tone="secondary">
            You: {game.powers}
          </Text>
          <Text size="small" weight={emphasize ? "semibold" : "normal"}>
            {game.turn}
          </Text>
          <Text size="small" tone="tertiary">
            Updated {game.updated}
          </Text>
        </Stack>
        <Button variant={emphasize ? "primary" : "secondary"}>Resume</Button>
      </Row>
    </div>
  );
}

function RankedView({ theme }: { theme: CanvasHostTheme }) {
  const [pace, setPace] = useState("live");
  const [asyncWindow, setAsyncWindow] = useState("48h");
  const [queueId, setQueueId] = useState(QUEUES[0].id);
  const [queued, setQueued] = useState(false);

  return (
    <Stack gap={16}>
      <H3 style={{ margin: 0 }}>Ranked queue</H3>
      <Stack gap={14}>
        <RankedFilters theme={theme} pace={pace} setPace={setPace} asyncWindow={asyncWindow} setAsyncWindow={setAsyncWindow} />
        <Stack gap={10}>
          <Text size="small" tone="secondary">
            Queue
          </Text>
          <Stack gap={8}>
            {QUEUES.map((q) => (
              <div key={q.id}>
                <QueueCard
                  theme={theme}
                  name={q.name}
                  players={q.players}
                  eta={q.eta}
                  selected={queueId === q.id}
                  onSelect={() => setQueueId(q.id)}
                />
              </div>
            ))}
          </Stack>
          <Row gap={8} align="center">
            <Button variant="primary" onClick={() => setQueued((v) => !v)}>
              {queued ? "Cancel queue" : "Find match"}
            </Button>
            {queued ? (
              <Pill size="sm" active>
                Searching · {pace === "async" ? asyncWindow : "live"} · {QUEUES.find((q) => q.id === queueId)?.name}
              </Pill>
            ) : (
              <Text size="small" tone="tertiary">
                Only one queue exists today; selector stays for later ladders.
              </Text>
            )}
          </Row>
        </Stack>
      </Stack>
    </Stack>
  );
}

function RoomsView({ theme, onOpenRoom }: { theme: CanvasHostTheme; onOpenRoom: () => void }) {
  return (
    <Stack gap={14}>
      <Row align="center" gap={10}>
        <H3 style={{ margin: 0 }}>Custom rooms</H3>
        <Spacer />
        <TextInput placeholder="Filter by host or name…" style={{ width: 200 }} />
        <Button variant="primary" onClick={onOpenRoom}>
          Create room
        </Button>
      </Row>
      <Stack gap={6}>
        {ROOMS.map((room) => (
          <button
            key={room.name}
            type="button"
            onClick={room.open ? onOpenRoom : undefined}
            style={{
              display: "grid",
              gridTemplateColumns: "1fr auto auto auto",
              gap: 12,
              alignItems: "center",
              textAlign: "left",
              border: `1px solid ${theme.stroke.tertiary}`,
              borderRadius: 6,
              padding: "10px 12px",
              background: theme.bg.editor,
              color: theme.text.primary,
              font: "inherit",
              cursor: room.open ? "pointer" : "default",
              opacity: room.open ? 1 : 0.55,
            }}
          >
            <Stack gap={2}>
              <Text weight="medium" style={{ fontSize: 13 }}>
                {room.name}
              </Text>
              <Text size="small" tone="tertiary">
                Host {room.host}
              </Text>
            </Stack>
            <Text size="small" tone="secondary">
              {room.seats}
            </Text>
            <Pill size="sm">{room.mode}</Pill>
            <Text size="small" weight="medium" style={{ color: room.open ? theme.accent.primary : theme.text.tertiary }}>
              {room.open ? "Join" : "Full"}
            </Text>
          </button>
        ))}
      </Stack>
    </Stack>
  );
}

function FriendsView({ theme }: { theme: CanvasHostTheme }) {
  const [friends, setFriends] = useState(FRIENDS);
  const [addName, setAddName] = useState("");
  const [selected, setSelected] = useState<string | null>("Mira");
  const [error, setError] = useState<string | null>(null);

  function addFriend() {
    const name = addName.trim();
    if (!name) return;
    if (friends.some((f) => f.name.toLowerCase() === name.toLowerCase())) {
      setError("Already on your list");
      return;
    }
    setFriends((prev) => [...prev, { name, status: "Online · idle", online: true }]);
    setSelected(name);
    setAddName("");
    setError(null);
  }

  function removeSelected() {
    if (!selected) return;
    setFriends((prev) => prev.filter((f) => f.name !== selected));
    setSelected(null);
    setError(null);
  }

  const onlineCount = friends.filter((f) => f.online).length;

  return (
    <Stack gap={14}>
      <Row align="center" gap={10}>
        <H3 style={{ margin: 0 }}>Friends</H3>
        <Pill size="sm">
          {onlineCount} online · {friends.length} total
        </Pill>
      </Row>
      <Row gap={6} align="center">
        <TextInput
          value={addName}
          onChange={(v) => {
            setAddName(v);
            setError(null);
          }}
          placeholder="Add by name…"
          style={{ flex: 1, maxWidth: 280 }}
        />
        <Button variant="secondary" onClick={addFriend}>
          Add
        </Button>
        <Button variant="ghost" disabled={!selected} onClick={removeSelected}>
          Remove selected
        </Button>
      </Row>
      {error ? (
        <Text size="small" tone="secondary">
          {error}
        </Text>
      ) : null}
      <Stack
        gap={2}
        style={{
          border: `1px solid ${theme.stroke.tertiary}`,
          borderRadius: 6,
          padding: 6,
          background: theme.bg.editor,
        }}
      >
        {friends.map((f) => (
          <div key={f.name}>
            <FriendRow
              theme={theme}
              name={f.name}
              status={f.status}
              online={f.online}
              selected={selected === f.name}
              onSelect={() => setSelected(f.name)}
              onRemove={() => {
                setFriends((prev) => prev.filter((x) => x.name !== f.name));
                if (selected === f.name) setSelected(null);
              }}
            />
          </div>
        ))}
      </Stack>
      <Text size="small" tone="tertiary">
        Simple presence list — online status and activity line only. No DMs.
      </Text>
    </Stack>
  );
}

function RoomView({ theme }: { theme: CanvasHostTheme }) {
  const [seats, setSeats] = useState<SeatState[]>(INITIAL_SEATS);
  const [bundles, setBundles] = useState<InviteBundle[]>(INITIAL_BUNDLES);
  const [draft, setDraft] = useState<{ label: string; seats: string[] } | null>(null);
  const [viewerIsHost, setViewerIsHost] = useState(true);
  const [nextId, setNextId] = useState(2);

  function bundleFor(seat: SeatState): InviteBundle | null {
    return seat.inviteId ? bundles.find((b) => b.id === seat.inviteId) ?? null : null;
  }

  function claim(name: string) {
    const seat = seats.find((s) => s.name === name);
    if (!seat || seat.taken || seat.inviteId) return;
    setSeats((prev) =>
      prev.map((s) => (s.name === name ? { ...s, taken: PROFILE.name, you: true, inviteId: null } : s)),
    );
  }

  function leave(name: string) {
    setSeats((prev) => prev.map((s) => (s.name === name ? { ...s, taken: null, you: false } : s)));
  }

  function kick(name: string) {
    setSeats((prev) =>
      prev.map((s) => (s.name === name ? { ...s, taken: null, you: false, inviteId: null } : s)),
    );
  }

  function cancelBundle(inviteId: string) {
    setBundles((prev) => prev.filter((b) => b.id !== inviteId));
    setSeats((prev) => prev.map((s) => (s.inviteId === inviteId ? { ...s, inviteId: null } : s)));
  }

  function openInvite(seatNames: string[]) {
    setDraft({ label: labelForSeats(seatNames), seats: seatNames });
  }

  function toggleDraftSeat(name: string) {
    setDraft((prev) => {
      if (!prev) return prev;
      const seatsNext = prev.seats.includes(name)
        ? prev.seats.filter((n) => n !== name)
        : [...prev.seats, name];
      return { seats: seatsNext, label: labelForSeats(seatsNext) };
    });
  }

  function createBundle(target: InviteTarget) {
    if (!draft || draft.seats.length === 0) return;
    const id = `inv-${nextId}`;
    setNextId((n) => n + 1);
    const bundle: InviteBundle = { id, label: draft.label, seats: draft.seats, target };
    setBundles((prev) => [...prev, bundle]);
    setSeats((prev) =>
      prev.map((s) => (draft.seats.includes(s.name) ? { ...s, inviteId: id, taken: null, you: false } : s)),
    );
    if (target.kind === "friend") setDraft(null);
  }

  function acceptBundle(inviteId: string) {
    const bundle = bundles.find((b) => b.id === inviteId);
    if (!bundle) return;
    setSeats((prev) =>
      prev.map((s) =>
        bundle.seats.includes(s.name) ? { ...s, taken: PROFILE.name, you: true, inviteId: null } : s,
      ),
    );
    setBundles((prev) => prev.filter((b) => b.id !== inviteId));
  }

  function blocFullyOpen(blocSeats: string[]): boolean {
    return blocSeats.every((name) => {
      const s = seats.find((x) => x.name === name);
      return s && !s.taken && !s.inviteId;
    });
  }

  const held = seats.filter((s) => s.you).map((s) => s.name);
  const inviteOpen = draft !== null;
  const pendingForGuest = !viewerIsHost
    ? bundles.find((b) => b.seats.some((name) => seats.find((s) => s.name === name)?.inviteId === b.id))
    : null;

  return (
    <Stack gap={14}>
      <Row align="center" gap={10} wrap>
        <H3 style={{ margin: 0 }}>Pacific scratch</H3>
        <Pill size="sm" active={viewerIsHost}>
          {viewerIsHost ? "You are host" : "Guest view"}
        </Pill>
        <Button variant="ghost" onClick={() => setViewerIsHost((v) => !v)}>
          Toggle host/guest
        </Button>
        <Spacer />
        <Button variant="ghost">Leave room</Button>
        <Button variant="primary" disabled={!viewerIsHost}>
          Start game
        </Button>
      </Row>

      {!viewerIsHost && pendingForGuest ? (
        <Callout tone="info" title={`${pendingForGuest.label} invite for you`}>
          {pendingForGuest.target.kind === "friend"
            ? `Host invited ${pendingForGuest.target.name} to ${pendingForGuest.seats.join(", ")}.`
            : `Invite link covers ${pendingForGuest.seats.join(", ")}.`}{" "}
          Accept claims every seat in the bundle.
          <Row gap={8} style={{ marginTop: 8 }}>
            <Button variant="primary" onClick={() => acceptBundle(pendingForGuest.id)}>
              Accept · claim {pendingForGuest.seats.length} seats
            </Button>
          </Row>
        </Callout>
      ) : null}

      <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 14 }}>
        <Stack gap={8}>
          <Row align="center" gap={8} wrap>
            <Text weight="semibold" size="small">
              Select power(s)
            </Text>
            {held.length > 0 ? (
              <Pill size="sm" active>
                You: {held.join(", ")}
              </Pill>
            ) : (
              <Text size="small" tone="tertiary">
                None claimed yet
              </Text>
            )}
          </Row>

          {viewerIsHost ? (
            <Row gap={6} wrap>
              <Button variant="secondary" onClick={() => openInvite([])}>
                Invite to seats
              </Button>
              {BLOCS.map((bloc) => {
                const ready = blocFullyOpen(bloc.seats);
                return (
                  <span key={bloc.id}>
                    <Button
                      variant="secondary"
                      disabled={!ready}
                      onClick={() => openInvite(bloc.seats)}
                    >
                      Invite {bloc.label}
                    </Button>
                  </span>
                );
              })}
            </Row>
          ) : null}

          {inviteOpen ? (
            <Text size="small" tone="secondary">
              Check open seats to include in this invite, then pick a friend or create a link on the right.
            </Text>
          ) : null}

          {seats.map((seat) => (
            <div key={seat.name}>
              <PowerSeat
                theme={theme}
                seat={seat}
                bundle={bundleFor(seat)}
                host={viewerIsHost}
                inviteOpen={inviteOpen}
                inDraft={draft?.seats.includes(seat.name) ?? false}
                onToggleDraft={() => toggleDraftSeat(seat.name)}
                onClaim={() => claim(seat.name)}
                onLeave={() => leave(seat.name)}
                onKick={() => kick(seat.name)}
                onInvite={() => openInvite([seat.name])}
                onCancelInvite={() => {
                  if (seat.inviteId) cancelBundle(seat.inviteId);
                }}
              />
            </div>
          ))}
          <Text size="small" tone="tertiary">
            Demo: you hold Axis; Allies is one pending invite. Seat-row Invite or top chips open the panel; check more
            seats before sending.
          </Text>
        </Stack>
        <Stack gap={14}>
          {draft ? (
            <InvitePanel
              theme={theme}
              label={draft.label}
              seats={draft.seats}
              onClose={() => setDraft(null)}
              onInviteFriend={(friendName) => createBundle({ kind: "friend", name: friendName })}
              onCreateLink={() => createBundle({ kind: "link", token: `t-${nextId}` })}
            />
          ) : (
            <>
              <OptionsPane theme={theme} host={viewerIsHost} />
              <Divider />
              <ChatPane theme={theme} compact />
            </>
          )}
        </Stack>
      </div>
    </Stack>
  );
}

export default function LobbyUiPrototypes() {
  const theme = useHostTheme();
  const [view, setView] = useState<ViewId>("games");

  function renderView() {
    switch (view) {
      case "games":
        return <GamesView theme={theme} />;
      case "ranked":
        return <RankedView theme={theme} />;
      case "rooms":
        return <RoomsView theme={theme} onOpenRoom={() => setView("room")} />;
      case "friends":
        return <FriendsView theme={theme} />;
      case "profile":
        return <ProfileView theme={theme} />;
      case "room":
        return <RoomView theme={theme} />;
    }
  }

  return (
    <Stack gap={20} style={{ padding: 20, maxWidth: 920 }}>
      <Stack gap={6}>
        <H1 style={{ margin: 0 }}>Lobby · Social rail</H1>
        <Text tone="secondary">
          Your games is the home surface. Ranked, Custom, and Friends sit under it in the rail. Profile lives at the
          bottom of the rail (and via the chrome name/rating pill). Room staging is reached from Custom.
        </Text>
      </Stack>

      <Row gap={6} wrap>
        {VIEWS.map((v) => (
          <span key={v.id}>
            <Pill active={view === v.id} onClick={() => setView(v.id)}>
              {v.label}
            </Pill>
          </span>
        ))}
      </Row>

      <RailShell theme={theme} view={view} setView={setView}>
        {renderView()}
      </RailShell>

      <Divider />

      <Stack gap={10}>
        <H2 style={{ margin: 0 }}>Surfaces</H2>
        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 12 }}>
          <Stack gap={6}>
            <Text weight="semibold" size="small">
              Your games (home)
            </Text>
            <Text size="small" tone="secondary">
              Default view · waiting-on-you first · Resume CTA · powers, phase, live/async
            </Text>
          </Stack>
          <Stack gap={6}>
            <Text weight="semibold" size="small">
              Ranked
            </Text>
            <Text size="small" tone="secondary">
              Live / Async · deadline chips · queue selector · Find match
            </Text>
          </Stack>
          <Stack gap={6}>
            <Text weight="semibold" size="small">
              Custom rooms
            </Text>
            <Text size="small" tone="secondary">
              Browser · create/join → room staging
            </Text>
          </Stack>
          <Stack gap={6}>
            <Text weight="semibold" size="small">
              Friends
            </Text>
            <Text size="small" tone="secondary">
              Add/remove · presence · rail online strip
            </Text>
          </Stack>
          <Stack gap={6}>
            <Text weight="semibold" size="small">
              Profile
            </Text>
            <Text size="small" tone="secondary">
              Icon + edit · username · rating · W–L–D · finished-game history
            </Text>
          </Stack>
          <Stack gap={6}>
            <Text weight="semibold" size="small">
              Room invites
            </Text>
            <Text size="small" tone="secondary">
              Bundles · top chips + seat Invite open panel · check seats while open · atomic accept/cancel
            </Text>
          </Stack>
        </div>
      </Stack>

      <Callout tone="info" title="Home = Your games">
        Landing on the lobby opens active tables, not matchmaking. Rail badge shows total games and how many need you.
        Profile is account chrome, not a play destination.
      </Callout>
    </Stack>
  );
}
