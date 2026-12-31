# ADR-0002: Rust CLI with TOML configuration

- Status: Accepted
- Date: 2026-12-31
- Decision-makers: founder

## Context

The tool manages local processes and is used from a terminal.

## Decision

Write The Forge in Rust as a command-line tool, configured with TOML. Make may be used for development tasks only, not as the user interface.

## Rationale

A single distributable binary and a readable, typed configuration format.

## Alternatives considered

Shell scripts and Make targets: quick to start, hard to keep consistent as state and errors grow.

## Consequences

Contributors need a Rust toolchain.
