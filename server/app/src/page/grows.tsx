import { useEffect, useRef, type ComponentProps, type RefObject } from "react";

/** A box for text that is as high as what is in it. */
export function Grows({ value, set, box, ...rest }: { value: string; set: (text: string) => void; box?: RefObject<HTMLTextAreaElement | null> } & Omit<ComponentProps<"textarea">, "value" | "onChange" | "ref">) {
  const own = useRef<HTMLTextAreaElement>(null);
  const ref = box ?? own;
  useEffect(() => {
    // Who goes on with a text goes on at its end.
    if (rest.autoFocus) ref.current!.setSelectionRange(value.length, value.length);
  }, []);
  useEffect(() => {
    const element = ref.current!;
    element.style.height = "auto";
    element.style.height = `${element.scrollHeight + element.offsetHeight - element.clientHeight}px`;
  }, [value, ref]);
  return <textarea rows={1} {...rest} data-first={rest.autoFocus || undefined} ref={ref} value={value} onChange={({ target }) => set(target.value)} />;
}
