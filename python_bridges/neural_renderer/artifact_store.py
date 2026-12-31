"""Content-Addressed Artifact Store keyed by SHA-256 DAG node content_hash."""

from __future__ import annotations

from dataclasses import dataclass, asdict
import hashlib
import json
from pathlib import Path
from typing import Any


@dataclass
class StoredNodeArtifact:
    node_id: str
    kind: str
    content_hash: str
    payload_path: str
    payload_sha256: str
    metadata: dict[str, Any]


class ContentAddressedStore:
    """Persistent SHA-256 content-addressed cache for KINO DAG render passes."""

    def __init__(self, root_dir: str | Path) -> None:
        self.root = Path(root_dir)
        self.root.mkdir(parents=True, exist_ok=True)

    def _entry_dir(self, content_hash: str) -> Path:
        prefix = content_hash[:2] if len(content_hash) >= 2 else "00"
        return self.root / prefix / content_hash

    def _meta_path(self, content_hash: str) -> Path:
        return self._entry_dir(content_hash) / "artifact.json"

    def has(self, content_hash: str) -> bool:
        meta = self._meta_path(content_hash)
        if not meta.exists():
            return False
        try:
            data = json.loads(meta.read_text(encoding="utf-8"))
            payload = Path(data["payload_path"])
            return payload.exists()
        except (OSError, KeyError, json.JSONDecodeError):
            return False

    def get(self, content_hash: str) -> StoredNodeArtifact | None:
        if not self.has(content_hash):
            return None
        data = json.loads(self._meta_path(content_hash).read_text(encoding="utf-8"))
        return StoredNodeArtifact(**data)

    def put_bytes(
        self,
        node_id: str,
        kind: str,
        content_hash: str,
        filename: str,
        data: bytes,
        metadata: dict[str, Any] | None = None,
    ) -> StoredNodeArtifact:
        entry_dir = self._entry_dir(content_hash)
        entry_dir.mkdir(parents=True, exist_ok=True)
        payload_path = entry_dir / filename
        payload_path.write_bytes(data)
        payload_sha256 = hashlib.sha256(data).hexdigest()

        artifact = StoredNodeArtifact(
            node_id=node_id,
            kind=kind,
            content_hash=content_hash,
            payload_path=str(payload_path),
            payload_sha256=payload_sha256,
            metadata=metadata or {},
        )
        self._meta_path(content_hash).write_text(
            json.dumps(asdict(artifact), indent=2, ensure_ascii=False),
            encoding="utf-8",
        )
        return artifact

    def put_json(
        self,
        node_id: str,
        kind: str,
        content_hash: str,
        filename: str,
        obj: dict[str, Any],
        metadata: dict[str, Any] | None = None,
    ) -> StoredNodeArtifact:
        encoded = json.dumps(obj, indent=2, sort_keys=True, ensure_ascii=False).encode("utf-8")
        return self.put_bytes(node_id, kind, content_hash, filename, encoded, metadata=metadata)
