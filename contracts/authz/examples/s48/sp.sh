#!/bin/bash
# SpiceDB as CI has it, on its own local Postgres database, GOMAXPROCS=$1.
set -e
S=/private/tmp/claude-501/s/197626335607/scratchpad/s48
psql -h localhost -d postgres -qc 'DROP DATABASE IF EXISTS kizuna_s48_authz WITH (FORCE)' -c 'CREATE DATABASE kizuna_s48_authz'
uri="postgres://localhost:5432/kizuna_s48_authz?sslmode=disable"
spicedb datastore migrate head --datastore-engine postgres --datastore-conn-uri "$uri" >"$S/mig.log" 2>&1
exec env GOMAXPROCS=$1 GOMEMLIMIT=200MiB SPICEDB_DISPATCH_CACHE_MAX_COST=32MiB SPICEDB_NS_CACHE_MAX_COST=16MiB \
 SPICEDB_DATASTORE_CONN_POOL_READ_MAX_OPEN=4 SPICEDB_DATASTORE_CONN_POOL_READ_MIN_OPEN=1 \
 SPICEDB_DATASTORE_CONN_POOL_WRITE_MAX_OPEN=2 SPICEDB_DATASTORE_CONN_POOL_WRITE_MIN_OPEN=1 \
 spicedb serve --grpc-preshared-key s48 --datastore-engine postgres --datastore-conn-uri "$uri" --dispatch-cluster-enabled=false --http-enabled=false \
 --grpc-addr 127.0.0.1:50971 --metrics-enabled=false --telemetry-endpoint= --log-level ${LOG:-warn}
