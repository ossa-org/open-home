export function Logo({ size = 28 }: { size?: number }) {
  return (
    <svg className="fill-ink" width={size} height={size} viewBox="0 0 240 240" aria-hidden="true">
      <path
        fillRule="evenodd"
        d="M134 16L204 72C214 80 218 88 218 100V200C218 220 208 230 188 230H180V214A60 52 0 0 0 60 214V230H52C32 230 22 220 22 200V100C22 88 26 80 36 72L106 16C115 9 125 9 134 16ZM120 80A31 31 0 1 0 120 142A31 31 0 1 0 120 80Z"
      />
    </svg>
  );
}
