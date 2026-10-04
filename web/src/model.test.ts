import { describe, expect, test } from "bun:test";
import { parseImportText } from "./import-parser";
import {
  computeStateValidity,
  effectivePairings,
  invalidPairingKeys,
  isForceValid,
  orderedEntries,
  toCommandLines,
  type AddedForce,
  type PendingState,
  type SnapshotAttractor,
  type SnapshotComponent,
  type SnapshotForce,
  type SnapshotPairing,
} from "./model";

const baseAttractor: SnapshotAttractor = {
  id: "A-01",
  name: "resilience",
  description: "system tolerates partial failure",
  positiveState: "graceful degradation",
  negativeState: "cascading failure",
};

const baseComponent: SnapshotComponent = {
  name: "cli",
  description: "command-line interface",
  status: "actual",
  architectureSet: "iter1",
};

const baseStressor: SnapshotForce = {
  id: "S-01",
  kind: "stressor",
  description: "queue backs up under load",
  attractorId: "A-01",
  naiveChangeOrFeature: "add retry",
  outcomes: "requests drain",
  shortname: "queue-overload",
  components: ["cli"],
};

function emptyState(overrides: Partial<PendingState> = {}): PendingState {
  return {
    baseAttractors: [],
    baseComponents: [],
    baseForces: [],
    basePersonas: [],
    baseTerms: [],
    addedAttractors: [],
    addedComponents: [],
    addedForces: [],
    addedPersonas: [],
    addedTerms: [],
    updatedAttractors: {},
    updatedComponents: {},
    updatedForces: {},
    updatedPersonas: {},
    updatedTerms: {},
    ...overrides,
  };
}

describe("isForceValid", () => {
  test("valid when all required fields are set and at least one component is toggled", () => {
    expect(
      isForceValid({
        description: "queue backs up under load",
        attractorId: "A-01",
        naiveChangeOrFeature: "add retry",
        components: ["cli"],
      }),
    ).toBe(true);
  });

  test("invalid when description is empty", () => {
    expect(
      isForceValid({
        description: "",
        attractorId: "A-01",
        naiveChangeOrFeature: "add retry",
        components: ["cli"],
      }),
    ).toBe(false);
  });

  test("invalid when attractor-shortname is empty", () => {
    expect(
      isForceValid({
        description: "d",
        attractorId: "",
        naiveChangeOrFeature: "add retry",
        components: ["cli"],
      }),
    ).toBe(false);
  });

  test("invalid when naive-change/feature is empty", () => {
    expect(
      isForceValid({
        description: "d",
        attractorId: "A-01",
        naiveChangeOrFeature: "",
        components: ["cli"],
      }),
    ).toBe(false);
  });

  test("invalid when zero components are toggled, even with all other fields set", () => {
    expect(
      isForceValid({
        description: "d",
        attractorId: "A-01",
        naiveChangeOrFeature: "add retry",
        components: [],
      }),
    ).toBe(false);
  });

  test("empty outcomes does NOT invalidate — outcomes is required:false in cli-schema.json", () => {
    // isForceValid's parameter type has no `outcomes` field at all: it is
    // never part of the check, by design.
    expect(
      isForceValid({
        description: "d",
        attractorId: "A-01",
        naiveChangeOrFeature: "add retry",
        components: ["cli"],
      }),
    ).toBe(true);
  });
});

describe("computeStateValidity", () => {
  test("a base force whose pending update blanks a required field becomes invalid", () => {
    const state = emptyState({
      baseAttractors: [baseAttractor],
      baseForces: [baseStressor],
      updatedForces: { "S-01": { description: "" } },
    });

    const validity = computeStateValidity(state);

    expect(validity.invalidForceIds.has("S-01")).toBe(true);
    expect(validity.invalidReasonsByForce["S-01"]).toContain("description");
  });

  test("an added force missing attractor-shortname is invalid, keyed by its tempId", () => {
    const addedForce: AddedForce = {
      tempId: "NEW-1",
      id: "",
      kind: "stressor",
      description: "d",
      attractorId: "",
      naiveChangeOrFeature: "n",
      outcomes: "",
      shortname: "",
      components: ["cli"],
    };
    const state = emptyState({ addedForces: [addedForce] });

    const validity = computeStateValidity(state);

    expect(validity.invalidForceIds.has("NEW-1")).toBe(true);
    expect(validity.invalidReasonsByForce["NEW-1"]).toContain("attractorId");
  });

  test("a fully valid base force with no pending update is not flagged invalid", () => {
    const state = emptyState({
      baseAttractors: [baseAttractor],
      baseForces: [baseStressor],
    });

    const validity = computeStateValidity(state);

    expect(validity.invalidForceIds.has("S-01")).toBe(false);
  });
});

describe("orderedEntries", () => {
  test("orders additions (component, attractor, persona, term, force) before all updates in the same bucket order", () => {
    const addedAttractor: SnapshotAttractor = {
      id: "",
      name: "new-attractor",
      description: "d",
      positiveState: "p",
      negativeState: "n",
    };
    const addedComponent: SnapshotComponent = {
      name: "gateway",
      description: "d",
      status: "proposed",
      architectureSet: "iter1",
    };
    const addedForce: AddedForce = {
      tempId: "NEW-1",
      id: "",
      kind: "stressor",
      description: "d",
      attractorId: "A-01",
      naiveChangeOrFeature: "n",
      outcomes: "",
      shortname: "",
      components: [], // no components: no synthetic update entry (see dedicated test below)
    };

    const state = emptyState({
      baseAttractors: [baseAttractor],
      baseForces: [baseStressor],
      addedAttractors: [addedAttractor],
      addedComponents: [addedComponent],
      addedForces: [addedForce],
      updatedAttractors: { "A-01": { description: "revised" } },
      updatedForces: { "S-01": { description: "revised" } },
    });

    expect(orderedEntries(state)).toEqual([
      { bucket: "component", action: "add", key: "gateway" },
      { bucket: "attractor", action: "add", key: "new-attractor" },
      { bucket: "force", action: "add", key: "NEW-1" },
      { bucket: "attractor", action: "update", key: "A-01" },
      { bucket: "force", action: "update", key: "S-01" },
    ]);
  });

  test("an added force with toggled components emits an add entry AND a synthetic update entry, both keyed by its tempId", () => {
    const addedForce: AddedForce = {
      tempId: "NEW-1",
      id: "",
      kind: "stressor",
      description: "d",
      attractorId: "A-01",
      naiveChangeOrFeature: "n",
      outcomes: "",
      shortname: "",
      components: ["cli"],
    };
    const state = emptyState({ addedForces: [addedForce] });

    expect(orderedEntries(state)).toEqual([
      { bucket: "force", action: "add", key: "NEW-1" },
      { bucket: "force", action: "update", key: "NEW-1" },
    ]);
  });

  test("terms are ordered last in both the add phase and the update phase", () => {
    const addedTerm = { term: "hyperliminal coupling", definition: "d" };
    const addedComponent: SnapshotComponent = {
      name: "gateway",
      description: "d",
      status: "proposed",
      architectureSet: "iter1",
    };
    const state = emptyState({
      addedComponents: [addedComponent],
      addedTerms: [addedTerm],
      updatedTerms: { "hyperliminal coupling": { definition: "revised" } },
      updatedComponents: { cli: { description: "revised" } },
      baseComponents: [baseComponent],
    });

    const entries = orderedEntries(state);
    const addIndices = entries
      .map((e, i) => ({ e, i }))
      .filter(({ e }) => e.action === "add")
      .map(({ i }) => i);
    const updateIndices = entries
      .map((e, i) => ({ e, i }))
      .filter(({ e }) => e.action === "update")
      .map(({ i }) => i);

    expect(Math.max(...addIndices)).toBeLessThan(Math.min(...updateIndices));
    expect(entries[entries.findIndex((e) => e.bucket === "term" && e.action === "add")]).toEqual(
      { bucket: "term", action: "add", key: "hyperliminal coupling" },
    );
    expect(entries[entries.length - 1]).toEqual({
      bucket: "term",
      action: "update",
      key: "hyperliminal coupling",
    });
  });
});

describe("toCommandLines", () => {
  test("renders a valid added stressor as a quoted `residual add stressor` line marked valid:true", () => {
    // A component is toggled on, so per "no components selected is
    // invalid" this row IS a valid, complete matrix row — the add line
    // ends up wrapped in a shell-variable capture (see the dedicated
    // with-components test below for why), but it must still report
    // valid:true since the underlying force passes isForceValid.
    const addedForce: AddedForce = {
      tempId: "NEW-1",
      id: "",
      kind: "stressor",
      description: "queue backs up under load",
      attractorId: "A-01",
      naiveChangeOrFeature: "add retry",
      outcomes: "requests drain",
      shortname: "queue-overload",
      components: ["cli"],
    };
    const state = emptyState({ addedForces: [addedForce] });

    const lines = toCommandLines(state);
    const addLine = lines.find((l) => l.line.includes("residual add stressor"));

    expect(addLine).toBeDefined();
    expect(addLine!.valid).toBe(true);
    expect(addLine!.line).toContain('--description "queue backs up under load"');
    expect(addLine!.line).toContain('--attractor-shortname "A-01"');
    expect(addLine!.line).toContain('--naive-change "add retry"');
  });

  test("marks the line invalid when the underlying force fails validation", () => {
    const addedForce: AddedForce = {
      tempId: "NEW-1",
      id: "",
      kind: "stressor",
      description: "",
      attractorId: "A-01",
      naiveChangeOrFeature: "add retry",
      outcomes: "",
      shortname: "",
      components: ["cli"],
    };
    const state = emptyState({ addedForces: [addedForce] });

    const lines = toCommandLines(state);
    const addLine = lines.find((l) => l.line.includes("residual add stressor"));

    expect(addLine).toBeDefined();
    expect(addLine!.valid).toBe(false);
  });

  test("marks the add line invalid when zero components are toggled, even with every text field set — 'no components selected is invalid' applies to the whole row, including its add line", () => {
    const addedForce: AddedForce = {
      tempId: "NEW-1",
      id: "",
      kind: "stressor",
      description: "queue backs up under load",
      attractorId: "A-01",
      naiveChangeOrFeature: "add retry",
      outcomes: "requests drain",
      shortname: "queue-overload",
      components: [],
    };
    const state = emptyState({ addedForces: [addedForce] });

    const lines = toCommandLines(state);
    const addLine = lines.find((l) => l.line.includes("residual add stressor"));

    expect(addLine).toBeDefined();
    expect(addLine!.valid).toBe(false);
  });

  test("round-trips a generated `add stressor` line through parseImportText", () => {
    // No components toggled, so this stays a plain, directly-runnable
    // `residual add ...` line with no shell-variable capture wrapper —
    // see the with-components tests below for that case.
    const addedForce: AddedForce = {
      tempId: "NEW-1",
      id: "",
      kind: "stressor",
      description: 'text with "quotes" inside',
      attractorId: "A-01",
      naiveChangeOrFeature: "add retry",
      outcomes: "requests drain",
      shortname: "queue-overload",
      components: [],
    };
    const state = emptyState({ addedForces: [addedForce] });

    const addLine = toCommandLines(state).find((l) =>
      l.line.startsWith("residual add stressor"),
    )!;
    const parsed = parseImportText(addLine.line);

    expect(parsed.errors).toHaveLength(0);
    expect(parsed.items).toHaveLength(1);
    const item = parsed.items[0]!;
    expect(item.kind).toBe("add");
    expect(item.type).toBe("stressor");
    expect(item.fields.description).toBe('text with "quotes" inside');
    expect(item.fields["attractor-shortname"]).toBe("A-01");
    expect(item.fields["naive-change"]).toBe("add retry");
  });

  test("an added force's real id is not known until `add stressor` actually runs (id is server-assigned and only printed on success as 'Added stressor S-NN'), but its shortname IS known up front, so the generated `add` line is a plain invocation and the synthetic component-toggle update addresses the force by --shortname, not by id or tempId", () => {
    const addedForce: AddedForce = {
      tempId: "NEW-1",
      id: "",
      kind: "stressor",
      description: "d",
      attractorId: "A-01",
      naiveChangeOrFeature: "n",
      outcomes: "",
      shortname: "new-stressor",
      components: ["cli"],
    };
    const state = emptyState({ addedForces: [addedForce] });
    const lines = toCommandLines(state);

    const addLine = lines.find((l) => l.line.includes("residual add stressor"))!;
    const updateLine = lines.find((l) => l.line.includes("residual update stressor"))!;

    // No shell-variable capture: the shortname is chosen by the caller
    // before the `add` line ever runs, so this is a plain CLI invocation.
    expect(addLine.line.startsWith("residual add stressor")).toBe(true);
    expect(addLine.line).toContain('--description "d"');
    expect(addLine.line).toContain('--shortname "new-stressor"');
    expect(addLine.line).not.toContain("$(");

    // The update line references the shortname, NOT the tempId or an id.
    expect(updateLine.line).toBe(
      'residual update stressor --shortname "new-stressor" --add-component "cli"',
    );
    expect(updateLine.line).not.toContain("NEW-1");

    // Unlike the old capture-wrapped form, this line round-trips cleanly
    // through parseImportText — it's a plain `residual` invocation.
    const parsed = parseImportText(updateLine.line);
    expect(parsed.errors).toHaveLength(0);
  });

  test("an updated base force's component diff emits --add-component for newly toggled-on components and --remove-component for toggled-off ones", () => {
    // baseStressor starts coupled only to "cli"; the update adds "gateway"
    // and drops "cli".
    const state = emptyState({
      baseAttractors: [baseAttractor],
      baseForces: [baseStressor],
      updatedForces: { "S-01": { components: ["gateway"] } },
    });

    const updateLine = toCommandLines(state).find((l) =>
      l.line.startsWith("residual update stressor"),
    )!;
    const parsed = parseImportText(updateLine.line);

    expect(parsed.errors).toHaveLength(0);
    const item = parsed.items[0]!;
    expect(item.fields.shortname).toBe("queue-overload");
    expect(item.multipleFields["add-component"]).toEqual(["gateway"]);
    expect(item.multipleFields["remove-component"]).toEqual(["cli"]);
  });

  test("round-trips a generated `add attractor` line through parseImportText", () => {
    const addedAttractor: SnapshotAttractor = {
      id: "",
      name: "new-attractor",
      description: "d",
      positiveState: "graceful",
      negativeState: "cascading",
    };
    const state = emptyState({ addedAttractors: [addedAttractor] });

    const addLine = toCommandLines(state).find((l) =>
      l.line.startsWith("residual add attractor"),
    )!;
    const parsed = parseImportText(addLine.line);

    expect(parsed.errors).toHaveLength(0);
    const item = parsed.items[0]!;
    expect(item.fields.name).toBe("new-attractor");
    expect(item.fields.description).toBe("d");
    expect(item.fields["positive-state"]).toBe("graceful");
    expect(item.fields["negative-state"]).toBe("cascading");
  });

  test("round-trips a generated `add component` line through parseImportText", () => {
    const addedComponent: SnapshotComponent = {
      name: "gateway",
      description: "edge api gateway",
      status: "proposed",
      architectureSet: "iter1",
    };
    const state = emptyState({ addedComponents: [addedComponent] });

    const addLine = toCommandLines(state).find((l) =>
      l.line.startsWith("residual add component"),
    )!;
    const parsed = parseImportText(addLine.line);

    expect(parsed.errors).toHaveLength(0);
    const item = parsed.items[0]!;
    expect(item.fields.name).toBe("gateway");
    expect(item.fields.status).toBe("proposed");
    expect(item.fields["architecture-set"]).toBe("iter1");
  });
});

// ---------------------------------------------------------------------------
// Pairings (P-35): two attractors at opposite poles of one dimension.
// ---------------------------------------------------------------------------

describe("pairings", () => {
  const DIMENSION = "machine capability relative to the operator";
  const ownership: SnapshotAttractor = {
    id: "A-02",
    name: "Decision Ownership",
    description: "d",
    positiveState: "ok",
    negativeState: "bad",
  };
  const power: SnapshotAttractor = {
    id: "A-03",
    name: "Powerful Model Availability",
    description: "d",
    positiveState: "ok",
    negativeState: "bad",
  };
  const basePairing: SnapshotPairing = {
    id: "AP-01",
    dimension: DIMENSION,
    northAttractorId: "A-02",
    southAttractorId: "A-03",
  };
  const pairingState = (overrides: Partial<PendingState> = {}): PendingState =>
    emptyState({ baseAttractors: [baseAttractor, ownership, power], ...overrides });
  const lineOf = (state: PendingState, prefix: string) => toCommandLines(state).find((l) => l.line.startsWith(prefix));
  const indexOf = (state: PendingState, prefix: string) =>
    toCommandLines(state).findIndex((l) => l.line.startsWith(prefix));

  test("add pairing names both attractors and the dimension", () => {
    const state = pairingState({
      addedPairings: [{ tempId: "NEW-PAIR-1", dimension: DIMENSION, northAttractorId: "A-02", southAttractorId: "A-03" }],
    });
    expect(lineOf(state, "residual add pairing")).toEqual({
      line: `residual add pairing --dimension "${DIMENSION}" --north "Decision Ownership" --south "Powerful Model Availability"`,
      valid: true,
    });
  });

  test("pairing add follows attractor adds, so it can name a staged attractor", () => {
    const state = pairingState({
      addedAttractors: [
        { id: "NEW-ATTR-1", name: "Operator Attention", description: "d", positiveState: "ok", negativeState: "bad" },
      ],
      addedPairings: [{ tempId: "NEW-PAIR-1", dimension: "focus", northAttractorId: "NEW-ATTR-1", southAttractorId: "A-01" }],
    });
    expect(indexOf(state, "residual add attractor")).toBeLessThan(indexOf(state, "residual add pairing"));
    expect(lineOf(state, "residual add pairing")?.line).toContain('--north "Operator Attention"');
    expect(lineOf(state, "residual add pairing")?.valid).toBe(true);
  });

  test("pairing lines precede force lines", () => {
    const addedForce: AddedForce = { ...baseStressor, id: "", tempId: "NEW-1", shortname: "new-force" };
    const state = pairingState({
      baseComponents: [baseComponent],
      addedForces: [addedForce],
      addedPairings: [{ tempId: "NEW-PAIR-1", dimension: DIMENSION, northAttractorId: "A-02", southAttractorId: "A-03" }],
    });
    expect(indexOf(state, "residual add pairing")).toBeGreaterThanOrEqual(0);
    expect(indexOf(state, "residual add pairing")).toBeLessThan(indexOf(state, "residual add stressor"));
  });

  test("update pairing emits only changed fields, poles by attractor name", () => {
    const state = pairingState({
      basePairings: [basePairing],
      updatedPairings: { "AP-01": { dimension: "operator reach", northAttractorId: "A-01" } },
    });
    expect(lineOf(state, "residual update pairing")).toEqual({
      line: `residual update pairing --id "AP-01" --dimension "operator reach" --north "resilience"`,
      valid: true,
    });
  });

  test("remove pairing precedes pairing adds, freeing its attractors", () => {
    const state = pairingState({
      basePairings: [basePairing],
      removedPairings: ["AP-01"],
      addedPairings: [{ tempId: "NEW-PAIR-1", dimension: "other", northAttractorId: "A-02", southAttractorId: "A-01" }],
    });
    expect(lineOf(state, "residual remove pairing")).toEqual({
      line: `residual remove pairing --id "AP-01"`,
      valid: true,
    });
    expect(indexOf(state, "residual remove pairing")).toBeLessThan(indexOf(state, "residual add pairing"));
    expect(lineOf(state, "residual add pairing")?.valid).toBe(true);
  });

  test("effectivePairings applies removals and updates, then appends adds", () => {
    const state = pairingState({
      basePairings: [basePairing],
      updatedPairings: { "AP-01": { dimension: "operator reach" } },
      addedPairings: [{ tempId: "NEW-PAIR-1", dimension: "x", northAttractorId: "A-01", southAttractorId: "A-04" }],
    });
    expect(effectivePairings(state)).toEqual([
      { key: "AP-01", id: "AP-01", dimension: "operator reach", northAttractorId: "A-02", southAttractorId: "A-03" },
      { key: "NEW-PAIR-1", id: "", dimension: "x", northAttractorId: "A-01", southAttractorId: "A-04" },
    ]);
    expect(effectivePairings(pairingState({ basePairings: [basePairing], removedPairings: ["AP-01"] }))).toEqual([]);
  });

  test("same attractor at both poles is invalid", () => {
    const state = pairingState({
      addedPairings: [{ tempId: "NEW-PAIR-1", dimension: DIMENSION, northAttractorId: "A-02", southAttractorId: "A-02" }],
    });
    expect(invalidPairingKeys(state)).toEqual(new Set(["NEW-PAIR-1"]));
    expect(lineOf(state, "residual add pairing")?.valid).toBe(false);
  });

  test("an attractor already in a base pairing makes the added pairing invalid", () => {
    const state = pairingState({
      basePairings: [basePairing],
      addedPairings: [{ tempId: "NEW-PAIR-1", dimension: "other", northAttractorId: "A-01", southAttractorId: "A-03" }],
    });
    expect(invalidPairingKeys(state)).toEqual(new Set(["NEW-PAIR-1"]));
  });

  test("of two added pairings sharing an attractor, only the later is invalid", () => {
    const state = pairingState({
      addedPairings: [
        { tempId: "NEW-PAIR-1", dimension: "a", northAttractorId: "A-01", southAttractorId: "A-02" },
        { tempId: "NEW-PAIR-2", dimension: "b", northAttractorId: "A-03", southAttractorId: "A-02" },
      ],
    });
    expect(invalidPairingKeys(state)).toEqual(new Set(["NEW-PAIR-2"]));
  });

  test("blank dimension and unknown attractor are invalid", () => {
    const state = pairingState({
      addedPairings: [
        { tempId: "NEW-PAIR-1", dimension: "  ", northAttractorId: "A-01", southAttractorId: "A-02" },
        { tempId: "NEW-PAIR-2", dimension: "b", northAttractorId: "A-03", southAttractorId: "A-99" },
      ],
    });
    expect(invalidPairingKeys(state)).toEqual(new Set(["NEW-PAIR-1", "NEW-PAIR-2"]));
  });
});
