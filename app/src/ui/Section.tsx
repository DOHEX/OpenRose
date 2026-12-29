import { View, type JSX } from "nsh";
import { Card, SmallTitle } from "nsh-miuix";

export interface SectionProps {
  title?: string;
  testID?: string;
  padded?: boolean;
  sharedBounds?: string;
  class?: string;
  children?: JSX.Element;
}

/** Miuix grouped section: optional `SmallTitle` above a rounded `Card`. */
export function Section(props: SectionProps) {
  return (
    <View>
      <If when={props.title}>{(title) => <SmallTitle text={title()} />}</If>
      <Card
        testID={props.testID}
        padded={props.padded ?? true}
        sharedBounds={props.sharedBounds}
        class={props.class}
      >
        {props.children}
      </Card>
    </View>
  );
}
