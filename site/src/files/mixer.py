"""Mix pigments and print the result."""

from dataclasses import dataclass, replace

GOLDEN_ANGLE = 137.5


@dataclass(frozen=True)
class Pigment:
    name: str
    lightness: float = 0.72
    hue: float = 78.0
    locked: bool = False

    def turned(self, degrees: float) -> "Pigment":
        """Return the same pigment, further around the color wheel."""
        if self.locked:
            return self
        return replace(self, hue=(self.hue + degrees) % 360)


def mix(base: Pigment, count: int = 5) -> list[Pigment]:
    # Locked pigments keep their hue.
    return [base.turned(i * GOLDEN_ANGLE) for i in range(count)]


async def main() -> None:
    ochre = Pigment("ochre")
    for index, pigment in enumerate(mix(ochre), start=1):
        print(f"{index}. {pigment.name}: {pigment.hue:.1f}")

    assert mix(ochre)[0] == ochre, "the first one never moves"


if __name__ == "__main__":
    import asyncio

    asyncio.run(main())
