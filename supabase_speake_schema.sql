-- GG-OPT Speake — Supabase 100% Cloud Schema (Friends, Presence, Chat & Call Signaling)
-- Cole e execute este script inteiro no SQL Editor do seu projeto Supabase (100% gratuito).

create table if not exists public.speake_users (
    tag text primary key,
    display_name text not null,
    relay_addr text not null default '',
    last_seen_ms bigint not null
);

create table if not exists public.speake_messages (
    id bigserial primary key,
    from_tag text not null,
    from_name text not null,
    to_tag text not null,
    body text not null,
    created_at timestamptz not null default now()
);

create index if not exists idx_speake_messages_to_id
    on public.speake_messages (to_tag, id);

create table if not exists public.speake_signals (
    id bigserial primary key,
    from_tag text not null,
    from_name text not null,
    to_tag text not null,
    kind text not null,
    relay_addr text not null default '',
    created_at timestamptz not null default now()
);

create index if not exists idx_speake_signals_to_id
    on public.speake_signals (to_tag, id);

-- RLS Policies para acesso direto via Supabase Anon Key
alter table public.speake_users enable row level security;
alter table public.speake_messages enable row level security;
alter table public.speake_signals enable row level security;

drop policy if exists "speake_users_all" on public.speake_users;
create policy "speake_users_all" on public.speake_users
    for all using (true) with check (true);

drop policy if exists "speake_messages_all" on public.speake_messages;
create policy "speake_messages_all" on public.speake_messages
    for all using (true) with check (true);

drop policy if exists "speake_signals_all" on public.speake_signals;
create policy "speake_signals_all" on public.speake_signals
    for all using (true) with check (true);
